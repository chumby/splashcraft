//! as3c: an ActionScript 3 compiler library.
//!
//! [`compile`] takes a [`Request`] (sources, SWCs, options, roots, timeline class descriptions)
//! and returns a [`Reply`] (ABC blocks in link order, defined classes, unresolved references,
//! metadata, diagnostics). [`check_syntax`] parses one unit without loading anything else.
//!
//! Library rules (requirements §2.1): nothing here prints or exits, every call owns all of its
//! state (re-entrant, nothing leaks between compiles), and all public types are `Send`.
//!
//! Status: [`compile`] runs legacy 5.5's batch compiler (M5, `batch`): class files from the source
//! paths and units, SWC libraries, one ABC block per unit in link order. Timeline classes (M6) and
//! `[Embed]` are not handled yet. See `PLAN.md`.

mod api;
pub mod batch;
pub mod codegen;
pub mod decompile;
pub mod script;
pub mod sema;
pub mod swc;
pub mod swf;
pub mod timeline;
pub mod vfs;

use std::collections::BTreeMap;
use std::sync::Arc;

pub use vfs::{DiskFs, Layered, MemoryFs, SourceProvider};

/// Identifies a compile unit in diagnostics: a file path, or an ID chosen by the caller (for
/// example a frame script inside a FLA). as3c only echoes it back.
pub type UnitId = String;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dialect {
    #[default]
    As3,
    Ecmascript,
}

/// A `CONFIG::NAME` constant, given as AS3 source text (`"true"`, `"42"`, `"'str'"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigConstant {
    pub namespace: String,
    pub name: String,
    pub value: String,
}

/// The `CONFIG::` constants legacy 5.5's default publish settings define
/// (`<AS3ConfigConst>CONFIG::FLASH_AUTHORING="true";</AS3ConfigConst>`; it compiles as the Boolean
/// `true`). [`Request::default`] uses them.
pub fn authoring_config() -> Vec<ConfigConstant> {
    vec![ConfigConstant { namespace: "CONFIG".into(), name: "FLASH_AUTHORING".into(), value: "true".into() }]
}

/// The warnings legacy 5.5 turns off (`en_US/Configuration/ActionScript 3.0/EnabledWarnings.xml`):
/// missing type declaration, missing namespace declaration, no super call, missing constructor, and
/// the AS2-migration warnings. [`Request::default`] uses them.
pub const DEFAULT_DISABLED_WARNINGS: [u32; 11] = [1008, 1084, 1114, 1104, 1044, 1034, 1030, 1086, 1038, 1082, 3573];

/// A class source the caller provides directly (an unsaved editor buffer, a script kept in a
/// FLA). It takes precedence over a file for the same class on the source paths.
#[derive(Clone, Debug)]
pub struct SourceUnit {
    /// Echoed in diagnostics; also the file name the compiler sees.
    pub unit_id: UnitId,
    /// The class (or other definition) the unit defines, dotted: `com.example.Main`.
    pub qualified_name: String,
    pub text: String,
}

/// The publish targets (folders under `Configuration/ActionScript 3.0`): legacy 5.5's, then the
/// players after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    Fp9,
    Fp10,
    #[default]
    Fp10_2,
    /// SWF Lite 4.
    SwfLite4,
    Air2_5,
    Air2_6,
    /// `FP10.3`: SWF Player 10.3 (SWF 12).
    Fp10_3,
    /// `FP11.0`: SWF Player 11.0 (SWF 13).
    Fp11_0,
    /// `FP11.1`: SWF Player 11.1 (SWF 14).
    Fp11_1,
    /// `FP11.2`: SWF Player 11.2 (SWF 15).
    Fp11_2,
    /// `FP11.3`: SWF Player 11.3 (SWF 16).
    Fp11_3,
    /// `FP11.4`: SWF Player 11.4 (SWF 17).
    Fp11_4,
    /// `FP11.5`: SWF Player 11.5 (SWF 18).
    Fp11_5,
    /// `FP11.6`: SWF Player 11.6 (SWF 19).
    Fp11_6,
    /// `FP11.7`: SWF Player 11.7 (SWF 20).
    Fp11_7,
    /// `FP11.8`: SWF Player 11.8 (SWF 21).
    Fp11_8,
    /// `FP11.9`: SWF Player 11.9 (SWF 22).
    Fp11_9,
    /// `AIR3.0`: AIR 3.0 (SWF 13).
    Air3_0,
    /// `AIR3.1`: AIR 3.1 (SWF 14).
    Air3_1,
    /// `AIR3.2`: AIR 3.2 (SWF 15).
    Air3_2,
    /// `AIR3.3`: AIR 3.3 (SWF 16).
    Air3_3,
    /// `AIR3.4`: AIR 3.4 (SWF 17).
    Air3_4,
    /// `AIR3.5`: AIR 3.5 (SWF 18).
    Air3_5,
    /// `AIR3.6`: AIR 3.6 (SWF 19).
    Air3_6,
    /// `AIR3.7`: AIR 3.7 (SWF 20).
    Air3_7,
    /// `AIR3.8`: AIR 3.8 (SWF 21).
    Air3_8,
    /// `AIR3.9`: AIR 3.9 (SWF 22).
    Air3_9,
}

impl Target {
    pub const ALL: [Target; 27] = [
        Target::Fp9,
        Target::Fp10,
        Target::Fp10_2,
        Target::SwfLite4,
        Target::Air2_5,
        Target::Air2_6,
        Target::Fp10_3,
        Target::Fp11_0,
        Target::Fp11_1,
        Target::Fp11_2,
        Target::Fp11_3,
        Target::Fp11_4,
        Target::Fp11_5,
        Target::Fp11_6,
        Target::Fp11_7,
        Target::Fp11_8,
        Target::Fp11_9,
        Target::Air3_0,
        Target::Air3_1,
        Target::Air3_2,
        Target::Air3_3,
        Target::Air3_4,
        Target::Air3_5,
        Target::Air3_6,
        Target::Air3_7,
        Target::Air3_8,
        Target::Air3_9,
    ];

    /// The target of a configuration folder name.
    pub fn from_folder(name: &str) -> Option<Target> {
        Target::ALL.into_iter().find(|t| t.folder() == name)
    }

    /// The configuration folder name (`FP10.2`, `Fl40`, `AIR2.6`, …).
    pub fn folder(self) -> &'static str {
        match self {
            Target::Fp9 => "FP9",
            Target::Fp10 => "FP10",
            Target::Fp10_2 => "FP10.2",
            Target::SwfLite4 => "Fl40",
            Target::Air2_5 => "AIR2.5",
            Target::Air2_6 => "AIR2.6",
            Target::Fp10_3 => "FP10.3",
            Target::Fp11_0 => "FP11.0",
            Target::Fp11_1 => "FP11.1",
            Target::Fp11_2 => "FP11.2",
            Target::Fp11_3 => "FP11.3",
            Target::Fp11_4 => "FP11.4",
            Target::Fp11_5 => "FP11.5",
            Target::Fp11_6 => "FP11.6",
            Target::Fp11_7 => "FP11.7",
            Target::Fp11_8 => "FP11.8",
            Target::Fp11_9 => "FP11.9",
            Target::Air3_0 => "AIR3.0",
            Target::Air3_1 => "AIR3.1",
            Target::Air3_2 => "AIR3.2",
            Target::Air3_3 => "AIR3.3",
            Target::Air3_4 => "AIR3.4",
            Target::Air3_5 => "AIR3.5",
            Target::Air3_6 => "AIR3.6",
            Target::Air3_7 => "AIR3.7",
            Target::Air3_8 => "AIR3.8",
            Target::Air3_9 => "AIR3.9",
        }
    }

    /// `playerglobal.swc` or `airglobal.swc`.
    pub fn global_swc_name(self) -> &'static str {
        if self.is_air() { "airglobal.swc" } else { "playerglobal.swc" }
    }

    /// Whether it is AIR, not a browser player.
    pub fn is_air(self) -> bool {
        self.folder().starts_with("AIR")
    }

    /// The SWF version legacy 5.5 publishes for the target (to be confirmed on legacy 5.5 for SWF
    /// Lite and AIR).
    pub fn swf_version(self) -> u8 {
        match self {
            Target::Fp9 => 9,
            Target::Fp10 | Target::SwfLite4 | Target::Air2_5 => 10,
            Target::Fp10_2 | Target::Air2_6 => 11,
            Target::Fp10_3 => 12,
            Target::Fp11_0 | Target::Air3_0 => 13,
            Target::Fp11_1 | Target::Air3_1 => 14,
            Target::Fp11_2 | Target::Air3_2 => 15,
            Target::Fp11_3 | Target::Air3_3 => 16,
            Target::Fp11_4 | Target::Air3_4 => 17,
            Target::Fp11_5 | Target::Air3_5 => 18,
            Target::Fp11_6 | Target::Air3_6 => 19,
            Target::Fp11_7 | Target::Air3_7 => 20,
            Target::Fp11_8 | Target::Air3_8 => 21,
            Target::Fp11_9 | Target::Air3_9 => 22,
        }
    }
}

/// A named instance on a timeline (legacy 5.5's `instanceNameNames` / `instanceNameTypes`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageInstance {
    pub name: String,
    /// Dotted: `flash.display.MovieClip`, or the symbol's linkage class (`Box`).
    pub type_qname: String,
}

/// One layer's script on one keyframe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameScript {
    /// 0-based, counted across scenes.
    pub frame_index: u32,
    /// Diagnostics in this script carry it, with lines and columns inside `source`.
    pub unit_id: UnitId,
    pub source: String,
}

/// A runtime IK armature of a timeline (an `<IKTree exportType="runtime">`): the class gets a
/// method `name` handing `xml` (the armature as a `<BridgeTree>`) to the runtime IK library. When
/// no armature of the timeline has `frames`, each method is
/// called from the constructor after `addFrameScript`; otherwise (all have them) an
/// `Event.FRAME_CONSTRUCTED` handler calls them all with the current frame, and each sets its
/// armature up when the frame is in its span and its root instance is new.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IkSetup {
    /// `__setIK_<root instance>_<scene>_<layer>_<frame>`.
    pub name: String,
    pub xml: String,
    /// The root instance's name.
    pub root_instance: String,
    /// The armature's span, first and last frame counted from 1.
    pub frames: Option<(u32, u32)>,
}

/// A timeline compiled into a class, as legacy 5.5's `MovieClipMaker` does: frame scripts become
/// methods `frame1`, `frame2`, … registered with `addFrameScript` in the constructor, their
/// definitions are hoisted into the class, and stage instances are declared as public variables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimelineClass {
    /// `widget_fla.MainTimeline` (the package is the SWF's name + `_fla`), a symbol's linkage
    /// class (`Box`, or a generated `widget_fla.Box_1`), or the document class.
    pub qualified_name: String,
    /// `flash.display.MovieClip`, or the symbol's base class.
    pub base_class: String,
    /// The class has a source (the document class, or a linkage class with a `.as` on the source
    /// path or in [`Request::units`]): frame scripts are added to it instead of a generated class.
    pub class_provided: bool,
    /// Diagnostics in code generated for the timeline (the `addFrameScript` call, stage instance
    /// declarations) carry this, with the line in the generated code (legacy 5.5 reports `Spr, Line
    /// 1 1180: Call to a possibly undefined method addFrameScript.`).
    pub unit_id: UnitId,
    pub stage_instances: Vec<StageInstance>,
    /// One per (layer, keyframe) with a script: for each frame, top layer first, without guide
    /// layers. Order across frames does not matter.
    pub frame_scripts: Vec<FrameScript>,
    /// Runtime IK armatures on the timeline.
    pub ik_setups: Vec<IkSetup>,
    /// Component instances' parameters (compiled clips' `parametersAsXML`).
    pub component_setups: Vec<ComponentSetup>,
    /// Text fields whose strings the Strings panel replaces at runtime (legacy 5.5's `__setStr_…`
    /// methods).
    pub string_setups: Vec<StringSetup>,
    /// ActionScript the constructor runs last (the main timeline's `fl.lang.Locale` set-up).
    pub locale_setup: String,
    /// Statements at the constructor's end: fonts registered.
    pub constructor_setup: String,
    /// Legacy 5.5's RSL preloader for the "event" preloader method
    /// (`AuthBatchCompiler.generateRSLPreloaderPlugs`, `inClassSWFPreloaderFormat`): appended as an
    /// include of its own after the constructor's.
    pub rsl_setup: String,
    /// Accessibility set-ups (the Accessibility panel's settings).
    pub accessibility: Accessibility,
}

/// A timeline's accessibility set-ups, as legacy 5.5 generates them: a method per instance with
/// settings (`__setAcc_<instance>_<scene>_<layer>_<frame>`, its `accessibilityProperties` made and
/// filled), one per tab index (`__setTab_…`), and the document's own settings on `root` (the main
/// timeline). The constructor calls the `__setAcc_` methods, sets `root`'s, then calls the
/// `__setTab_` methods.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accessibility {
    pub instances: Vec<AccessibilitySetup>,
    /// (method name, instance, tab index).
    pub tabs: Vec<(String, String, u32)>,
    /// The document's properties and their values as ActionScript source, in order.
    pub root: Vec<(String, String)>,
}

/// An instance's accessibility properties: (property, value as ActionScript source), in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilitySetup {
    pub name: String,
    pub instance: String,
    pub properties: Vec<(String, String)>,
}

/// A text field whose string ID the Strings panel replaces at runtime: a method `name`
/// (`__setStr_<instance>_<scene>_<layer>_<frame>`) that puts the string in the field once the
/// language is loaded, or has `fl.lang.Locale` do it when it is (the field, or before it exists
/// `{parent: this, instanceName: instance}`); the constructor calls it after the component
/// set-ups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringSetup {
    pub name: String,
    pub instance: String,
    pub id: String,
}

/// A component instance's parameters, set when the class is constructed (legacy 5.5's publish of an
/// FLVPlayback): a method `name` (`__setProp_<instance>_<scene>_<layer>_<frame>`, in the class's
/// package namespace) that turns the instance's `componentInspectorSetting` on, sets each property,
/// then turns it off again, each switch in its own `try`/`catch (e:Error)`; the constructor calls
/// it after `addFrameScript`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentSetup {
    pub name: String,
    pub instance: String,
    /// Property name and its value as ActionScript source (`"center"`, `true`, `0.85`,
    /// `6710886`), in the order to set them.
    pub properties: Vec<(String, String)>,
    /// The properties among them that are Collections (a List's `dataProvider`): set, in
    /// their place, to a new collection filled with an item per entry.
    pub collections: Vec<(String, ComponentCollection)>,
}

/// A Collection parameter's value: a new `class` (`fl.data.DataProvider`) with, for each item, a
/// new `item_class` (`fl.data.SimpleCollectionItem`) given the item's fields and added with
/// `addItem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentCollection {
    pub class: String,
    pub item_class: String,
    /// Each item's fields: name and value as ActionScript source (`"a"`, `1`).
    pub items: Vec<Vec<(String, String)>>,
}

/// A request to compile (requirements §2.3). Paths are read through the [`SourceProvider`].
#[derive(Clone, Debug)]
pub struct Request {
    pub target: Target,
    /// `playerglobal.swc` / `airglobal.swc` for the target. Its classes are never linked.
    pub global_swc: String,
    /// Directories searched for `pkg/Name.as`, in order.
    pub source_paths: Vec<String>,
    /// SWC files, or directories whose `.swc` files are all used. Classes used from them are linked
    /// into the output (legacy 5.5's "Library path").
    pub library_paths: Vec<String>,
    /// Like `library_paths`, but nothing is linked (legacy 5.5's "External library path").
    pub external_library_paths: Vec<String>,
    /// Defaults to the target's.
    pub swf_version: Option<u8>,
    pub strict: bool,
    pub warnings: bool,
    pub dialect: Dialect,
    /// Defaults to legacy 5.5's ([`authoring_config`]: `CONFIG::FLASH_AUTHORING`); add to it rather
    /// than replace it to keep legacy 5.5's behaviour.
    pub config: Vec<ConfigConstant>,
    /// Emit `debugfile`/`debugline` so Test Movie stack traces have line numbers.
    pub debug: bool,
    pub omit_trace: bool,
    /// Qualified (dotted) names of the classes to compile; everything they use follows. In legacy
    /// 5.5's order: the document class, linkage classes, classes exported for ActionScript.
    pub roots: Vec<String>,
    /// Timelines compiled into classes, in legacy 5.5's order: symbol timelines first, then the
    /// main timeline (or the document class). A `class_provided` class is compiled from its source
    /// and need not be in `roots`.
    pub timeline_classes: Vec<TimelineClass>,
    /// Legacy 5.5's "Automatically declare stage instances". Generated timeline classes declare
    /// their stage instances either way (as legacy 5.5 does); a `class_provided` one only with it
    /// on.
    pub declare_stage_instances: bool,
    /// The file name of generated timeline classes' main program, seen as their debug file name
    /// (legacy 5.5: the FLA's folder with a trailing `/`).
    pub timeline_folder: String,
    pub units: Vec<SourceUnit>,
    /// Warning codes turned off. Defaults to legacy 5.5's ([`DEFAULT_DISABLED_WARNINGS`]); empty
    /// reports every warning ASC knows.
    pub disabled_warnings: Vec<u32>,
    /// Merge all output into one ABC block, as legacy 5.5's publish does (`ASCFLAG_OPTIMIZE`:
    /// constant pools merged, metadata dropped, debug information dropped unless `debug`, peephole
    /// optimizations). Legacy 5.5 turns it off when it exports a SWC, which needs one block per
    /// script.
    pub merge_abc: bool,
    /// The publish also writes a SWC (legacy 5.5's "Export SWC" publish setting): no merge,
    /// whatever `merge_abc` says, and each block carries its catalog dependencies
    /// ([`AbcBlock::catalog_deps`]).
    pub swc_export: bool,
    /// The qualified names of timeline classes and roots in the order legacy 5.5's IDE adds their
    /// plugs: the symbols in its order, a timeline class or a linkage class each, then the main
    /// timeline. The order decides the output's where inheritance leaves it open. Names not listed
    /// follow: timeline classes, then roots.
    pub plug_order: Vec<String>,
    /// Publish Settings' "Export classes in frame" later than 1 (legacy 5.5's
    /// `ASCFLAG_CALC_LOADER_FRAME`): the classes the first frame needs go in a block of their own
    /// ([`AbcBlock::loader_frame`]), written in frame 1; the rest in the export frame.
    pub loader_frame: Option<LoaderFrame>,
    /// Linked classes (dotted, with the class each has to extend): a library symbol's
    /// `flash.display.MovieClip` (a Sprite is let through) or `flash.display.SimpleButton`,
    /// the document class's MovieClip… Others are error 5000.
    pub expected_bases: Vec<(String, String)>,
}

/// What [`Request::loader_frame`] starts from (legacy 5.5's `markLoaderFramePlugs`): these classes
/// and everything they depend on go in the loader frame.
#[derive(Clone, Debug, Default)]
pub struct LoaderFrame {
    /// The document class, or the main timeline's class (dotted).
    pub root: String,
    /// The classes of the symbols on stage before the export frame (dotted).
    pub on_stage: Vec<String>,
}

impl Default for Request {
    fn default() -> Request {
        Request {
            target: Target::Fp10_2,
            global_swc: String::new(),
            source_paths: Vec::new(),
            library_paths: Vec::new(),
            external_library_paths: Vec::new(),
            swf_version: None,
            strict: true,
            warnings: true,
            dialect: Dialect::As3,
            config: authoring_config(),
            debug: false,
            omit_trace: false,
            roots: Vec::new(),
            timeline_classes: Vec::new(),
            declare_stage_instances: true,
            timeline_folder: String::new(),
            units: Vec::new(),
            disabled_warnings: DEFAULT_DISABLED_WARNINGS.to_vec(),
            merge_abc: true,
            swc_export: false,
            plug_order: Vec::new(),
            loader_frame: None,
            expected_bases: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warning,
    Error,
}

/// A diagnostic. `code` and `message` follow the ASC/Flex numbering (1120, 1046, 3596, …).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub unit_id: UnitId,
    /// 1-based.
    pub line: u32,
    /// 1-based, counted as ASC counts them.
    pub column: u32,
    pub severity: Severity,
    pub code: u32,
    pub message: String,
}

/// One ABC block, ready for a `DoABC` tag. With [`Request::merge_abc`] (legacy 5.5's publish) there
/// is one block holding everything; without it, one per compiled unit.
#[derive(Clone, Debug)]
pub struct AbcBlock {
    /// The DoABC tag's name. Legacy 5.5 writes an empty name for the merged block and for unmerged
    /// blocks of a normal publish; it names blocks after their class (`com/example/Main`) only when
    /// it exports a SWC. as3c gives unmerged blocks the class name.
    pub name: String,
    /// The unit: its `unit_id` for source, `swc(script)` for a library SWC script. For the
    /// merged block, the first unit's.
    pub unit_id: UnitId,
    /// The dotted class name the unit was compiled for (the first unit's, merged).
    pub class_name: String,
    /// From a library SWC, copied unchanged (never for the merged block).
    pub from_swc: bool,
    /// The DoABC flag `kDoAbcLazyInitializeFlag` (1); legacy 5.5 always sets it.
    pub lazy_init: bool,
    pub bytes: Vec<u8>,
    /// [`Request::swc_export`]: the script's `<dep>`s for the SWC's `catalog.xml`, (name as
    /// `pkg:Name`, type `i`/`n`/`s`/`e`), in legacy 5.5's order.
    pub catalog_deps: Vec<(String, String)>,
    /// [`Request::loader_frame`]: the block goes in frame 1, not the export frame.
    pub loader_frame: bool,
}

#[derive(Clone, Debug)]
pub struct DefinedClass {
    /// Dotted: `com.example.Main`.
    pub qualified_name: String,
    /// Dotted; empty when there is none (interfaces).
    pub base_class: String,
    pub is_interface: bool,
    /// Index into [`Reply::abc_blocks`].
    pub abc_block: usize,
}

#[derive(Clone, Debug)]
pub struct UnresolvedReference {
    pub name: String,
    pub unit_id: UnitId,
    pub line: u32,
    pub column: u32,
}

/// A metadata tag the IDE may have to act on, such as `[Embed]` or `[SWF]`.
#[derive(Clone, Debug)]
pub struct MetadataTag {
    /// The unit it appears in.
    pub unit_id: UnitId,
    pub name: String,
    pub values: Vec<(Option<String>, String)>,
}

/// AS3 text generated for a timeline class, with a map from generated lines to source units.
#[derive(Clone, Debug)]
pub struct GeneratedSource {
    pub qualified_name: String,
    pub text: String,
    /// generated line (1-based) → (unit, line in that unit).
    pub line_map: BTreeMap<u32, (UnitId, u32)>,
}

/// The result of [`compile`] (requirements §2.4).
#[derive(Clone, Debug, Default)]
pub struct Reply {
    /// In link order.
    pub abc_blocks: Vec<AbcBlock>,
    pub classes: Vec<DefinedClass>,
    pub unresolved: Vec<UnresolvedReference>,
    pub metadata: Vec<MetadataTag>,
    /// Linkage classes that had no source and were generated (the IDE warns about these).
    pub generated_linkage_classes: Vec<String>,
    pub generated_sources: Vec<GeneratedSource>,
    pub diagnostics: Vec<Diagnostic>,
    /// The `[Embed]` assets, one per asset class. as3c compiles their classes (Flex's generated
    /// `Owner_var` classes, or a class carrying a class-level `[Embed]`) but does not transcode the
    /// files: the IDE builds the define tag for each and links it to `class_name` with a
    /// SymbolClass entry, as legacy 5.5 does.
    pub embeds: Vec<EmbeddedAsset>,
    /// An `[Embed]` (or other Flex metadata) needs Flex's `mx.core` classes and no `flex.swc` is on
    /// the library path. Legacy 5.5 then asks to add `$(FlexSDK)/frameworks/libs/flex.swc` (legacy
    /// 5.5 ships Flex 4.0's in `ActionScript 3.0/flex_sdk/4.0.0`) and compiles again.
    pub needs_flex_sdk: bool,
}

/// What kind of define tag an embedded asset becomes (Flex's transcoders).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmbedKind {
    /// DefineBits*: JPEG, PNG, GIF, or a bitmap symbol from a SWF.
    Bitmap,
    /// DefineSprite: an image with a scale grid or smoothing, SVG, a one-frame SWF symbol.
    Sprite,
    /// DefineSprite with more than one frame (a SWF symbol).
    MovieClip,
    /// DefineSound (MP3, or a sound symbol).
    Sound,
    /// DefineFont (TTF/OTF/…, or a font from a SWF).
    Font,
    /// DefineButton (a SWF symbol).
    Button,
    /// DefineText (a SWF symbol), placed in a sprite.
    Text,
    /// DefineBinaryData (`mimeType="application/octet-stream"`).
    BinaryData,
    /// A whole SWF: its bytes become a DefineBinaryData for the generated loader's
    /// `dataClass` (`<class>_dataClass`).
    Swf,
    /// Another SWF symbol (shape, edit text, …), linked as a sprite.
    Other,
}

/// An `[Embed]` asset for the IDE to build.
#[derive(Clone, Debug)]
pub struct EmbeddedAsset {
    /// Dotted name of the class the asset is linked to.
    pub class_name: String,
    /// The unit whose `[Embed]` it is.
    pub unit_id: UnitId,
    pub kind: EmbedKind,
    /// The transcoder's MIME type (`image/png`, `application/x-shockwave-flash`, …).
    pub mime_type: String,
    /// The source file as resolved through the [`SourceProvider`] (`None` when it has none).
    pub source: Option<String>,
    /// The `[Embed]` attributes in source order, with `_file`, `_line`, `_column` (and
    /// `exportSymbol`, `_resolvedSource` as Flex adds them): `symbol`, `scaleGridTop`,
    /// `fontName`, `unicodeRange`, `compression`, …
    pub attributes: Vec<(String, String)>,
}

impl Reply {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|d| d.severity == Severity::Error)
    }
}

/// Compile a request. Never prints or exits; panics in the compiler are caught and reported as
/// an error diagnostic.
pub fn compile(request: &Request, fs: Arc<dyn SourceProvider>) -> Reply {
    api::compile(request, fs)
}

/// Parse one unit for live error marks, without loading SWCs or other units.
pub fn check_syntax(unit_id: &str, text: &str) -> Vec<Diagnostic> {
    let opts = as3c_syntax::ParseOptions { as3_dialect: true, vectors: true, save_comments: true, ..Default::default() };
    let mut shared = as3c_syntax::SharedState::default();
    let parsed = as3c_syntax::parse_str(text, unit_id, &opts, &mut shared);
    parsed
        .errors
        .into_iter()
        .map(|e| Diagnostic {
            unit_id: if e.origin == unit_id { unit_id.to_string() } else { e.origin },
            line: e.line,
            column: e.column,
            severity: Severity::Error,
            code: e.code,
            message: e.message,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send<T: Send>() {}

    #[test]
    fn public_types_are_send() {
        assert_send::<Request>();
        assert_send::<Reply>();
        assert_send::<Arc<dyn SourceProvider>>();
    }
}
