//! JSFL, legacy 5.5's JavaScript API (PLAN §12a), on the Boa engine.
//!
//! J1 scope: the read API. `fl` (`openDocument`, `getDocumentDOM`, `documents`, `trace`, `version`,
//! `outputPanel`), `FLfile` (`read`, `write`, `exists`, `createFolder`), and the document tree:
//! `Document`, `Timeline`, `Layer`, `Frame`, `Element` and its kinds, `Library` items, `Matrix`,
//! text runs and filters. Property names, presence per object type and values follow legacy 5.5
//! (checked with legacy 5.5's `dump.jsfl`).
//!
//! The document tree is a snapshot: Rust computes each object's properties ([`snapshot`]) and
//! a prelude script builds the JSFL objects from it. Files go through a [`Host`], so the
//! crate also runs in a browser.

pub mod bounds;
pub mod e4x;
pub mod edit;
pub mod events;
pub mod files;
pub mod geometry;
mod labels;
pub mod panels;
pub mod publishing;
mod sent;
pub mod snapshot;
pub mod swf_code;
pub mod swf_panel;
pub mod tool;
pub mod xmlui;

use std::cell::RefCell;

use boa_engine::{Context, JsResult, JsString, JsValue, NativeFunction, Source};

/// File access for `FLfile` and `fl.openDocument`, by `file:///` URI.
pub trait Host {
    fn read(&mut self, uri: &str) -> Option<Vec<u8>>;
    fn write(&mut self, uri: &str, data: &[u8], append: bool) -> bool;
    fn exists(&mut self, uri: &str) -> bool;
    fn create_folder(&mut self, uri: &str) -> bool;
    /// Shows an XMLUI dialog (or its updated state) and returns what the user did next.
    /// Hosts without a user interface cancel it.
    fn dialog(&mut self, _dialog: &xmlui::Dialog) -> xmlui::Event {
        xmlui::Event::Cancel
    }
    /// `fl.browseForFileURL` / `browseForFolderURL`: asks the user for a file or folder and
    /// returns its platform path, `None` when they cancel. Hosts without a user interface
    /// cancel.
    fn browse(&mut self, _request: &files::Browse) -> Option<String> {
        None
    }
    /// `document.testMovie`: plays `swf` (named `name`, a stage of `size` pixels) as
    /// Control ▸ Test Movie does. Hosts without a player ignore it.
    fn test_movie(&mut self, _name: &str, _swf: &[u8], _size: (f32, f32)) {}
    /// `fl.configURI`: the folder holding the user's configuration (Motion Presets and
    /// the like), a `file:///` URI ending in "/". Hosts without one have none.
    fn config_uri(&mut self) -> Option<String> {
        None
    }
    /// What publishing needs besides the document (`document.publish`, `exportSWF`): the AS2 class
    /// path, legacy 5.5's ActionScript 3.0 folder, the publish time. Hosts without them publish
    /// what they can.
    fn publish_options(&mut self) -> ide_publish::Options {
        ide_publish::Options::default()
    }
    /// A folder's entries: (name, is a folder). Hosts without files have none.
    fn list_folder(&mut self, _uri: &str) -> Option<Vec<(String, bool)>> {
        None
    }
    /// Deletes a file, or a folder and its contents.
    fn remove(&mut self, _uri: &str) -> bool {
        false
    }
    /// A file's size and dates.
    fn file_info(&mut self, _uri: &str) -> Option<files::FileInfo> {
        None
    }
    /// `FLfile.setAttributes`: `attrs` letters N (none), R (read-only), W (writable, over
    /// R), H (hidden), V (visible, over H), A (archive). False when the file isn't there.
    fn set_attributes(&mut self, _uri: &str, _attrs: &str) -> bool {
        false
    }
    /// `swfPanel.call(function, args…)`: calls the Window SWF panel at `path` (its
    /// `ExternalInterface.addCallback` function `function`) and returns the result; `None`
    /// when there is none (no such callback, or the panel isn't running). Hosts without
    /// panels have none.
    fn swf_panel_call(
        &mut self,
        _path: &str,
        _function: &str,
        _args: &[serde_json::Value],
    ) -> Option<serde_json::Value> {
        None
    }
    /// `swfPanel.setFocus()`: gives the panel at `path` the keyboard focus.
    fn swf_panel_focus(&mut self, _path: &str) {}
    /// `fl.exportSWFContents`' frames: each frame (from 1) of a SWF's main timeline drawn by
    /// the player at `scale` times the stage, as a PNG file.
    fn swf_frames(
        &mut self,
        _swf: &[u8],
        _stage: (f64, f64),
        _scale: f64,
        _transparent: bool,
        _frames: &[u16],
    ) -> Result<Vec<(u16, Vec<u8>)>, String> {
        Err("frames are drawn by SplashCraft's player, which this host lacks".into())
    }
    /// `fl.scriptURI`: the running script's file (`file:///` URI), if it came from one.
    fn script_uri(&mut self) -> Option<String> {
        None
    }
}

/// A host for the local file system (desktop only).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Default)]
pub struct LocalFiles;

/// The local path of a `file:///` URI (percent escapes decoded). Legacy 5.5 on the Mac also accepts
/// `file:///Volume%20Name/...`; that form is not supported.
pub fn uri_to_path(uri: &str) -> String {
    let rest = uri.strip_prefix("file://").unwrap_or(uri);
    let b = rest.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            // (`None` inside a character: `100%日`.)
            && let Some(Ok(v)) = rest.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16))
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    let path = String::from_utf8_lossy(&out).into_owned();
    if cfg!(windows) {
        drive_path(path)
    } else {
        path
    }
}

/// Windows: `file:///C:/x` is `C:/x`, not `/C:/x`.
fn drive_path(mut path: String) -> String {
    if let [b'/', d, b':', ..] = path.as_bytes()
        && d.is_ascii_alphabetic()
    {
        path.remove(0);
    }
    path
}

#[cfg(not(target_arch = "wasm32"))]
impl Host for LocalFiles {
    fn read(&mut self, uri: &str) -> Option<Vec<u8>> {
        std::fs::read(uri_to_path(uri)).ok()
    }
    fn write(&mut self, uri: &str, data: &[u8], append: bool) -> bool {
        use std::io::Write as _;
        let path = uri_to_path(uri);
        if !append {
            return files::write_safely(std::path::Path::new(&path), data).is_ok();
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut f| f.write_all(data))
            .is_ok()
    }
    fn exists(&mut self, uri: &str) -> bool {
        std::path::Path::new(&uri_to_path(uri)).exists()
    }
    fn create_folder(&mut self, uri: &str) -> bool {
        std::fs::create_dir_all(uri_to_path(uri)).is_ok()
    }
    fn list_folder(&mut self, uri: &str) -> Option<Vec<(String, bool)>> {
        let mut out: Vec<(String, bool)> = std::fs::read_dir(uri_to_path(uri))
            .ok()?
            .flatten()
            .map(|e| {
                let dir = e.file_type().is_ok_and(|t| t.is_dir());
                (e.file_name().to_string_lossy().into_owned(), dir)
            })
            .collect();
        out.sort();
        Some(out)
    }
    fn remove(&mut self, uri: &str) -> bool {
        let p = uri_to_path(uri);
        let p = std::path::Path::new(&p);
        if p.is_dir() {
            std::fs::remove_dir_all(p).is_ok()
        } else {
            std::fs::remove_file(p).is_ok()
        }
    }
    fn file_info(&mut self, uri: &str) -> Option<files::FileInfo> {
        let m = std::fs::metadata(uri_to_path(uri)).ok()?;
        let secs = |t: std::io::Result<std::time::SystemTime>| {
            t.ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs())
        };
        let path = std::path::PathBuf::from(uri_to_path(uri));
        Some(files::FileInfo {
            size: m.len(),
            modified: secs(m.modified()),
            created: secs(m.created()),
            is_dir: m.is_dir(),
            read_only: m.permissions().readonly(),
            hidden: hidden(&path, &m),
        })
    }
    fn set_attributes(&mut self, uri: &str, attrs: &str) -> bool {
        let path = uri_to_path(uri);
        let Ok(m) = std::fs::metadata(&path) else {
            return false;
        };
        let a = attrs.to_ascii_uppercase();
        // W over R; N clears read-only. Hidden and archive are the file system's own flags,
        // which the standard library can't set: they are left as they are.
        let read_only = if a.contains('W') || a.contains('N') {
            Some(false)
        } else if a.contains('R') {
            Some(true)
        } else {
            None
        };
        if let Some(r) = read_only {
            let mut p = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(r);
            return std::fs::set_permissions(&path, p).is_ok();
        }
        true
    }
}

/// What publishing needs besides the document, asked for at each publish
/// ([`Host::publish_options`]).
pub type PublishOptions = std::sync::Arc<dyn Fn() -> ide_publish::Options + Send + Sync>;

/// [`LocalFiles`] with publishing's settings (the user's ActionScript 2.0 `Classes` and the
/// like) and the running script's file (a `file:///` URI), if it came from one.
#[cfg(not(target_arch = "wasm32"))]
pub struct LocalFilesWith(pub PublishOptions, pub Option<String>);

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for LocalFilesWith {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalFilesWith").finish_non_exhaustive()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Host for LocalFilesWith {
    fn publish_options(&mut self) -> ide_publish::Options {
        (self.0)()
    }
    fn script_uri(&mut self) -> Option<String> {
        self.1.clone()
    }
    fn read(&mut self, uri: &str) -> Option<Vec<u8>> {
        LocalFiles.read(uri)
    }
    fn write(&mut self, uri: &str, data: &[u8], append: bool) -> bool {
        LocalFiles.write(uri, data, append)
    }
    fn exists(&mut self, uri: &str) -> bool {
        LocalFiles.exists(uri)
    }
    fn create_folder(&mut self, uri: &str) -> bool {
        LocalFiles.create_folder(uri)
    }
    fn list_folder(&mut self, uri: &str) -> Option<Vec<(String, bool)>> {
        LocalFiles.list_folder(uri)
    }
    fn remove(&mut self, uri: &str) -> bool {
        LocalFiles.remove(uri)
    }
    fn file_info(&mut self, uri: &str) -> Option<files::FileInfo> {
        LocalFiles.file_info(uri)
    }
    fn set_attributes(&mut self, uri: &str, attrs: &str) -> bool {
        LocalFiles.set_attributes(uri, attrs)
    }
}

/// Whether a file is hidden: Windows' hidden attribute, else a name starting with ".".
#[cfg(not(target_arch = "wasm32"))]
fn hidden(_path: &std::path::Path, _m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        _m.file_attributes() & 2 != 0
    }
    #[cfg(not(windows))]
    _path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
}

/// A host with no files (a browser without file access): reads find nothing, writes fail.
#[derive(Debug, Default)]
pub struct NoFiles;

impl Host for NoFiles {
    fn read(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn write(&mut self, _: &str, _: &[u8], _: bool) -> bool {
        false
    }
    fn exists(&mut self, _: &str) -> bool {
        false
    }
    fn create_folder(&mut self, _: &str) -> bool {
        false
    }
}

/// The host for scripts run in the app: the file system on the desktop, none in a browser.
pub fn default_host() -> Box<dyn Host> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Box::new(LocalFiles)
    }
    #[cfg(target_arch = "wasm32")]
    {
        Box::new(NoFiles)
    }
}

/// Whether a script changed a document (what it would save differs).
pub fn changed(before: &ide_model::Document, after: &ide_model::Document) -> bool {
    before.save().files != after.save().files
}

/// What a script produced.
#[derive(Debug, Default)]
pub struct Outcome {
    /// `fl.trace` and `fl.outputPanel.trace` output, one line per call.
    pub output: String,
    /// `fl.outputPanel.clear()` was called: the Output panel's earlier text goes (`output`
    /// is what was traced after).
    pub output_cleared: bool,
    /// The uncaught error that ended the script, if any.
    pub error: Option<String>,
    /// The script's value (its last expression) as a string, as `String(value)` gives it:
    /// what `MMExecute` returns to a panel. `None` after an error.
    pub result: Option<String>,
    /// The documents open when the script ended (closed ones left out), as edited.
    pub documents: Vec<(String, ide_model::Document)>,
    /// The changes to the documents the script was given, one step per call that changed one (as
    /// legacy 5.5's History lists a command's calls), in order.
    pub steps: Vec<ScriptStep>,
    /// The documents the script was given, by their place in the list it got, as edited
    /// (`None`: it closed that one).
    pub given: Vec<Option<ide_model::Document>>,
    /// For each document given, the file the script saved it to (a `file:///` URI), and
    /// whether nothing changed it after that save; `None`: it wasn't saved.
    pub saved: Vec<Option<(String, bool)>>,
    /// For each document given, the group (or drawing object) left open for editing (legacy 5.5
    /// stays in group-editing mode after the script).
    pub groups: Vec<Option<edit::GroupMode>>,
    /// For each document given, where the script left it: the timeline, frame and layer, and
    /// what it left selected; `None`: as they were, or nothing the script did.
    pub places: Vec<Option<Place>>,
    /// Documents the script made or opened and left open: name, document, and the file it
    /// was opened from or saved to (a `file:///` URI).
    pub opened: Vec<(String, ide_model::Document, Option<String>)>,
    /// The Tools panel as the script left it (fill, stroke, the Text tool's settings, the
    /// Deco tool's, the tool chosen and its options), for the app to take back.
    pub toolbar: Option<edit::Toolbar>,
    /// What the script asked of the app, in order.
    pub requests: Vec<AppRequest>,
}

/// Where a script left a document ([`Outcome::places`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub timeline: ide_model::TimelineRef,
    pub frame: u32,
    pub layer: usize,
    pub selection: Vec<ide_command::ElementPath>,
    /// A selected part of a keyframe's merge shape.
    pub part: Option<(ide_command::FramePath, ide_geom::select::Part)>,
}

/// Something a script asks the app to do once it has run.
#[derive(Debug, Clone, PartialEq)]
pub enum AppRequest {
    /// `fl.clipCopyString`: the text onto the clipboard.
    CopyText(String),
    /// `fl.openScript(uri, kind, className)`: a file in the script editor, or a new script
    /// of `kind` (`AS`, `AS3_CLASS`, `JSFL` …) when there is no file.
    OpenScript {
        uri: Option<String>,
        kind: String,
        class: Option<String>,
    },
    /// `fl.closeAllPlayerDocuments`: the Test Movie windows close.
    ClosePlayers,
    /// `timeline.startPlayback` (true) / `stopPlayback`: Control ▸ Play on the stage.
    Playback(bool),
    /// `fl.quit`: File ▸ Quit, asking about changed documents (true) or giving them up.
    Quit(bool),
}

/// One call's changes to a document given to the script: `command` takes the document from
/// before the call to after it, `inverse` back.
#[derive(Debug, Clone)]
pub struct ScriptStep {
    /// The document's name.
    pub document: String,
    /// Its place in the list of documents the script was given.
    pub index: usize,
    /// The step's name, as legacy 5.5 names it ("Fill Color"; `labels`).
    pub label: String,
    /// The JSFL that does the same: the call, after the calls before it that changed
    /// nothing (selections, the current frame and layer, the toolbar), if all of them can
    /// be written down.
    pub jsfl: Option<String>,
    pub command: ide_command::Command,
    pub inverse: ide_command::Command,
}

/// History steps kept for a document the script was given.
#[derive(Debug, Default)]
struct StepLog {
    steps: Vec<ScriptStep>,
    /// JSFL of the calls since the last step that changed nothing (`None`: one of them can't
    /// be written down).
    pending: Option<String>,
    /// The last step's number, if its method makes several edits (prelude.js `oneStep`).
    number: Option<u64>,
}

struct OpenDoc {
    name: String,
    doc: ide_model::Document,
    state: edit::DocState,
    /// For documents given to the script: its calls as History steps.
    log: Option<StepLog>,
    /// The URI it was opened from or last saved to.
    uri: Option<String>,
    /// When it was made or opened (XMP's CreateDate for a document without a packet).
    created: Option<String>,
    /// A save in this script wrote (or kept) its XMP packet: later saves leave it.
    xmp_saved: bool,
    /// Saved by the script: whether nothing has changed it since.
    saved: Option<bool>,
    /// Changed since it was made, opened, saved or reverted (`document.canRevert`).
    modified: bool,
    /// Its file is of an older format (a binary FLA), which a plain `save()` would replace.
    converted: bool,
}

/// An FLA's document; a binary one (FLA v5 … v10) converted, with what the conversion left
/// out.
pub fn load_fla(
    bytes: &[u8],
    name: &str,
) -> Result<(ide_model::Document, Option<Vec<String>>), String> {
    let (files, notes) = if ide_flabin::is_ole(bytes) {
        let c = ide_flabin::xfl::convert(bytes, name)?;
        (c.files, Some(c.notes))
    } else {
        let files = ide_xfl::XflFiles::from_zip(bytes).map_err(|e| e.to_string())?;
        (files, None)
    };
    let doc = ide_model::Document::load(&files).map_err(|e| e.to_string())?;
    Ok((doc, notes))
}

impl OpenDoc {
    fn place(&self) -> Place {
        Place {
            timeline: self.state.timeline.clone(),
            frame: self.state.frame,
            layer: self.state.layer,
            selection: self.state.selection.clone(),
            part: self.state.part.clone(),
        }
    }

    fn new(name: String, doc: ide_model::Document) -> Self {
        let state = edit::DocState::of(&doc);
        Self {
            name,
            doc,
            state,
            log: None,
            uri: None,
            created: None,
            xmp_saved: false,
            saved: None,
            modified: false,
            converted: false,
        }
    }
}

struct State {
    host: Box<dyn Host>,
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
    docs: Vec<Option<OpenDoc>>,
    output: String,
    output_cleared: bool,
    /// Documents `fl.createDocument` has made.
    untitled: u32,
    toolbar: edit::Toolbar,
    /// Open XMLUI dialogs (innermost last).
    dialogs: Vec<xmlui::Dialog>,
    /// An extensible tool's settings, input and drawing layer.
    tool: tool::ToolState,
    /// The last publish's errors and warnings (`fl.compilerErrors`).
    compiler: Vec<ide_publish::Message>,
    /// `clipCopy` / `clipCut`'s elements.
    clipboard: Vec<ide_model::PageElement>,
    /// The document the clipboard's elements came from (their library items, for a paste
    /// into another document).
    clipboard_doc: Option<std::sync::Arc<ide_model::Document>>,
    clipboard_home: Option<(usize, ide_model::TimelineRef)>,
    /// The armature they are all of.
    clip_armature: Option<ide_model::Layer>,
    /// The document whose state holds the copied frames, layers and motions.
    clips_in: Option<usize>,
    /// What the script asked of the app ([`AppRequest`]).
    requests: Vec<AppRequest>,
    /// `library.copyItems` / `cutItems`' items (their document and names).
    library_clip: Option<(Box<ide_model::Document>, Vec<String>)>,
    /// How many documents the script was given (the first of `docs`).
    given: usize,
    /// The one of them that is current at the start (`None`: the last).
    current: Option<usize>,
    /// Where the documents given were at the start.
    places: Vec<Place>,
    /// The engine's number among all ([`events`]).
    engine: u64,
    /// What each document object has been sent, by its number (prelude.js `__key`).
    sent: std::collections::HashMap<u32, sent::Known>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|s| s.borrow_mut().as_mut().map(f))
}

pub(crate) fn arg_string(args: &[JsValue], i: usize, ctx: &mut Context) -> JsResult<String> {
    match args.get(i) {
        Some(v) if !v.is_undefined() => Ok(v.to_string(ctx)?.to_std_string_escaped()),
        _ => Ok(String::new()),
    }
}

fn host_read(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    let data = with_state(|s| s.host.read(&uri)).flatten();
    Ok(match data {
        // Without a UTF-8 BOM, as legacy 5.5 reads text.
        Some(b) => JsValue::from(JsString::from(
            String::from_utf8_lossy(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).as_ref(),
        )),
        None => JsValue::undefined(),
    })
}

/// `__builtinPreset(name)`: a built-in Motion Preset's XML (`""`: the names, as JSON).
fn host_builtin_preset(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let name = arg_string(args, 0, ctx)?;
    let text = if name.is_empty() {
        let names: Vec<&str> = ide_command::builtin_presets::all()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        Some(format!(
            "[{}]",
            names
                .iter()
                .map(|n| format!("\"{n}\""))
                .collect::<Vec<_>>()
                .join(",")
        ))
    } else {
        ide_command::builtin_presets::get(&name)
    };
    Ok(text.map_or(JsValue::undefined(), |t| {
        JsValue::from(JsString::from(t.as_str()))
    }))
}

fn host_config_uri(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(match with_state(|s| s.host.config_uri()).flatten() {
        Some(u) => JsValue::from(JsString::from(u.as_str())),
        None => JsValue::undefined(),
    })
}

fn host_write(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    let text = arg_string(args, 1, ctx)?;
    let append = arg_string(args, 2, ctx)? == "append";
    Ok(JsValue::from(
        with_state(|s| s.host.write(&uri, text.as_bytes(), append)).unwrap_or(false),
    ))
}

fn host_exists(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    Ok(JsValue::from(
        with_state(|s| s.host.exists(&uri)).unwrap_or(false),
    ))
}

fn host_create_folder(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    Ok(JsValue::from(
        with_state(|s| s.host.create_folder(&uri)).unwrap_or(false),
    ))
}

fn host_trace(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let msg = arg_string(args, 0, ctx)?;
    with_state(|s| {
        s.output.push_str(&msg);
        s.output.push('\n');
    });
    Ok(JsValue::undefined())
}

fn js_error(msg: impl Into<String>) -> boa_engine::JsError {
    boa_engine::JsError::from_opaque(JsValue::from(JsString::from(msg.into().as_str())))
}

/// `__xmlPanel(src, isString)`: shows the XMLUI dialog in file `src` (or the XML `src`)
/// through the host, running its scripts and handlers, and returns the result object
/// (`{dismiss, …values}`) as JSON.
fn host_xml_panel(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let src = arg_string(args, 0, ctx)?;
    let is_string = args.get(1).is_some_and(JsValue::to_boolean);
    let xml = if is_string {
        src
    } else {
        with_state(|s| s.host.read(&src))
            .flatten()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .ok_or_else(|| js_error(format!("xmlPanel: can't read {src}")))?
    };
    let d = xmlui::parse(&xml).map_err(js_error)?;
    let scripts = d.scripts.clone();
    let handler = |id: &str, event: &str| {
        with_state(|s| {
            s.dialogs
                .last()
                .and_then(|d| d.handlers.get(&(id.to_owned(), event.to_owned())).cloned())
        })
        .flatten()
    };
    with_state(|s| s.dialogs.push(d));
    // Handlers run in the script's context; an error in one is reported, not fatal.
    let run = |ctx: &mut Context, code: &str| {
        if let Err(e) = ctx.eval(Source::from_bytes(code)) {
            with_state(|s| {
                s.output.push_str(&format!("XMLUI: {e}\n"));
            });
        }
    };
    for code in &scripts {
        run(ctx, code);
    }
    if let Some(code) = handler("", "load") {
        run(ctx, &code);
    }
    let accepted = loop {
        let dismissed = with_state(|s| s.dialogs.last().and_then(|d| d.dismissed)).flatten();
        if let Some(a) = dismissed {
            break a;
        }
        let ev = with_state(|s| {
            let d = s.dialogs.last().cloned().unwrap_or_default();
            s.host.dialog(&d)
        })
        .unwrap_or(xmlui::Event::Cancel);
        let merge = |v: std::collections::BTreeMap<String, String>| {
            with_state(|s| {
                if let Some(d) = s.dialogs.last_mut() {
                    d.values.extend(v);
                }
            });
        };
        match ev {
            xmlui::Event::Accept(v) => {
                merge(v);
                if let Some(code) = handler("", "accept") {
                    run(ctx, &code);
                }
                break true;
            }
            xmlui::Event::Cancel => {
                if let Some(code) = handler("", "cancel") {
                    run(ctx, &code);
                }
                break false;
            }
            xmlui::Event::Command(id, v) | xmlui::Event::Change(id, v) => {
                let event = if handler(&id, "command").is_some() {
                    "command"
                } else {
                    "change"
                };
                merge(v);
                if let Some(code) = handler(&id, event) {
                    run(ctx, &code);
                }
            }
        }
    };
    let d = with_state(|s| s.dialogs.pop())
        .flatten()
        .unwrap_or_default();
    let json = serde_json::to_string(&d.result(accepted)).unwrap_or_default();
    Ok(JsValue::from(JsString::from(json.as_str())))
}

/// `__xmlui(op, name, valueJson)`: `fl.xmlui` on the innermost open dialog; returns JSON.
fn host_xmlui(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use serde_json::{Value, json};
    let op = arg_string(args, 0, ctx)?;
    let name = arg_string(args, 1, ctx)?;
    let v: Value = serde_json::from_str(&arg_string(args, 2, ctx)?).unwrap_or(Value::Null);
    let r = with_state(|s| {
        let d = s.dialogs.last_mut().ok_or("no XMLUI dialog is open")?;
        let item = |o: &Value| {
            (
                o["label"].as_str().unwrap_or_default().to_owned(),
                o["value"].as_str().unwrap_or_default().to_owned(),
            )
        };
        Ok::<Value, &str>(match op.as_str() {
            "accept" | "cancel" => {
                d.dismissed = Some(op == "accept");
                Value::Null
            }
            "get" => d.values.get(&name).map_or(Value::Null, |v| json!(v)),
            "set" => {
                d.values
                    .insert(name, v.as_str().unwrap_or_default().to_owned());
                Value::Null
            }
            "getEnabled" => json!(!d.disabled.get(&name).copied().unwrap_or(false)),
            "setEnabled" => {
                d.disabled.insert(name, !v.as_bool().unwrap_or(true));
                Value::Null
            }
            "getVisible" => json!(!d.hidden.get(&name).copied().unwrap_or(false)),
            "setVisible" => {
                d.hidden.insert(name, !v.as_bool().unwrap_or(true));
                Value::Null
            }
            "getItem" => {
                let cur = d.values.get(&name).cloned().unwrap_or_default();
                d.items
                    .get(&name)
                    .and_then(|l| l.iter().find(|i| i.1 == cur))
                    .map_or(Value::Null, |(l, v)| json!({ "label": l, "value": v }))
            }
            "setItem" => {
                let new = item(&v);
                let cur = d.values.get(&name).cloned().unwrap_or_default();
                let list = d.items.entry(name.clone()).or_default();
                match list.iter_mut().find(|i| i.1 == cur) {
                    Some(i) => *i = new.clone(),
                    None => list.push(new.clone()),
                }
                d.values.insert(name, new.1);
                Value::Null
            }
            "setItems" => {
                let list: Vec<(String, String)> = v
                    .as_array()
                    .map(|a| a.iter().map(item).collect())
                    .unwrap_or_default();
                let cur = d.values.get(&name).cloned().unwrap_or_default();
                if !list.iter().any(|i| i.1 == cur) {
                    let first = list.first().map(|i| i.1.clone()).unwrap_or_default();
                    d.values.insert(name.clone(), first);
                }
                d.items.insert(name, list);
                Value::Null
            }
            _ => return Err("unknown xmlui call"),
        })
    })
    .unwrap_or(Err("no script is running"))
    .map_err(js_error)?;
    Ok(JsValue::from(JsString::from(r.to_string().as_str())))
}

/// `__xmlParse(text)`: XML text as a JSON tree (see [`e4x::parse_json`]), or a thrown
/// SyntaxError.
fn host_xml_parse(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let text = arg_string(args, 0, ctx)?;
    match e4x::parse_json(&text) {
        Ok(j) => Ok(JsValue::from(JsString::from(j.as_str()))),
        Err(e) => Err(boa_engine::JsError::from_opaque(JsValue::from(
            JsString::from(e.as_str()),
        ))),
    }
}

fn host_clear_output(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    with_state(|s| {
        s.output.clear();
        s.output_cleared = true;
    });
    Ok(JsValue::undefined())
}

fn host_output(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let out = with_state(|s| s.output.clone()).unwrap_or_default();
    Ok(JsValue::from(JsString::from(out.as_str())))
}

/// Opens a document: returns its index, or -1.
fn host_open(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    let i = with_state(|s| {
        let path = uri_to_path(&uri);
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        // `…/name.xfl`: an uncompressed document, the files of its folder.
        let (mut doc, notes) = if uri.to_ascii_lowercase().ends_with(".xfl") {
            let dir = uri.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
            let mut files = Vec::new();
            folder_files(s.host.as_mut(), &dir, "", &mut files);
            let x = ide_xfl::XflFiles::from_files(files);
            (ide_model::Document::load(&x).ok()?, None)
        } else {
            let bytes = s.host.read(&uri)?;
            load_fla(&bytes, &name).ok()?
        };
        // Damaged: a script that saves it would lose what couldn't be read, unseen.
        if doc.other.damaged {
            return None;
        }
        // Classic tweens with Snap go on their guides, as legacy 5.5 opens a file.
        ide_command::snap_classic_on_open(&mut doc);
        // No 3D in an ActionScript 2.0 document, as legacy 5.5 opens one.
        ide_command::flatten_3d_on_open(&mut doc);
        for n in notes.iter().flatten() {
            s.output
                .push_str(&format!("{name}: left out in converting it: {n}\n"));
        }
        let mut d = OpenDoc::new(name, doc);
        d.converted = notes.is_some();
        d.uri = Some(uri.clone());
        d.created = s.host.publish_options().publish_time;
        s.docs.push(Some(d));
        Some(s.docs.len() - 1)
    })
    .flatten();
    Ok(JsValue::from(i.map_or(-1, |i| i as i32)))
}

/// The files under folder `dir` (keys relative to it, under `prefix`), macOS's `._*` and
/// `.DS_Store` left out.
fn folder_files(host: &mut dyn Host, dir: &str, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    for (name, folder) in host.list_folder(dir).unwrap_or_default() {
        if name.starts_with("._") || name == ".DS_Store" {
            continue;
        }
        let key = format!("{prefix}{name}");
        let uri = format!("{dir}/{name}");
        if folder {
            folder_files(host, &uri, &format!("{key}/"), out);
        } else if let Some(b) = host.read(&uri) {
            out.push((key, b));
        }
    }
}

/// `__snapshot(doc, key)`: what differs in the document since it was last read for the
/// object `key` ([`sent`]), all of it at first.
fn host_snapshot(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    let key = args.get(1).map_or(Ok(0.0), |v| v.to_number(ctx))? as u32;
    let json = with_state(|s| {
        let d = s.docs.get(i)?.as_ref()?;
        let posed = shown(d);
        let doc = posed.as_ref().unwrap_or(&d.doc);
        let at = (&d.state.timeline, d.state.scene);
        let known = s.sent.entry(key).or_default();
        Some(known.since(doc, &d.name, i, at, s.fonts.as_ref()))
    })
    .flatten()
    .unwrap_or_else(|| "null".into());
    Ok(JsValue::from(JsString::from(json.as_str())))
}

/// What motion tweens have at the playhead, as it shows there.
fn shown(d: &OpenDoc) -> Option<ide_model::Document> {
    ide_command::motion::posed_doc(&d.doc, &d.state.timeline, d.state.frame)
}

/// `__symbolTimeline(doc, key, name)`: a symbol's timeline, the first time a script asks for
/// it (then `__snapshot` keeps it up to date).
fn host_symbol_timeline(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    let key = args.get(1).map_or(Ok(0.0), |v| v.to_number(ctx))? as u32;
    let name = arg_string(args, 2, ctx)?;
    let json = with_state(|s| {
        let d = s.docs.get(i)?.as_ref()?;
        let posed = shown(d);
        let doc = posed.as_ref().unwrap_or(&d.doc);
        s.sent.get_mut(&key)?.ask(doc, &name, s.fonts.as_ref())
    })
    .flatten()
    .unwrap_or_else(|| "null".into());
    Ok(JsValue::from(JsString::from(json.as_str())))
}

/// `__forget(key)`: the object `key` has nothing (no key: none has).
fn host_forget(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let key = args.first().map(|v| v.to_number(ctx)).transpose()?;
    with_state(|s| match key {
        Some(k) => {
            s.sent.remove(&(k as u32));
        }
        None => s.sent.clear(),
    });
    Ok(JsValue::undefined())
}

/// `__geometry(doc, locator)`: a shape's vertices, edges, half-edges and contours (JSON).
fn host_geometry(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    let loc: Vec<serde_json::Value> =
        serde_json::from_str(&arg_string(args, 1, ctx)?).unwrap_or_default();
    let json = with_state(|s| {
        let d = s.docs.get(i)?.as_ref()?;
        Some(geometry::of_shapes(&geometry::locate(&d.doc, &loc)?).to_string())
    })
    .flatten()
    .unwrap_or_else(|| "null".into());
    Ok(JsValue::from(JsString::from(json.as_str())))
}

/// How many documents were open before the script started.
fn host_preloaded(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        with_state(|s| s.docs.len() as i32).unwrap_or(0),
    ))
}

/// The given document current at the start (-1: the last).
fn host_current_preloaded(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        with_state(|s| s.current.map_or(-1, |i| i as i32)).unwrap_or(-1),
    ))
}

fn host_close(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    with_state(|s| {
        if let Some(d) = s.docs.get_mut(i) {
            *d = None;
        }
    });
    Ok(JsValue::undefined())
}

/// `fl.createDocument()`: a new document ("Untitled-N"); returns its index.
fn host_create(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let i = with_state(|s| {
        s.untitled += 1;
        let name = format!("Untitled-{}", s.untitled);
        let mut doc = ide_model::Document::new_blank(&name);
        // Preferences ▸ General ▸ Named anchor on Scene.
        if s.toolbar.app.named_anchor {
            ide_command::scene::anchor_scenes(&mut doc);
        }
        s.toolbar.app.view_defaults.apply(&mut doc);
        let mut d = OpenDoc::new(name, doc);
        d.created = s.host.publish_options().publish_time;
        s.docs.push(Some(d));
        s.docs.len() - 1
    });
    Ok(JsValue::from(i.map_or(-1, |i| i as i32)))
}

/// `fl.saveDocument(doc, uri)`: writes the document as a zipped FLA (an uncompressed folder
/// for a `.xfl` uri); without `uri`, to the file it came from. Saving a document that had a file to another one makes its sounds'
/// and bitmaps' source paths relative to the new folder (`ide_command::source_path`).
fn host_save(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    let uri = arg_string(args, 1, ctx)?;
    let ok = with_state(|s| {
        let Some(Some(d)) = s.docs.get_mut(i) else {
            return false;
        };
        let given = !uri.is_empty() && uri != "undefined";
        // (A converted document needs a name given: its file is of the older format.)
        let Some(target) = (if given {
            Some(uri.clone())
        } else {
            d.uri.clone().filter(|_| !d.converted)
        }) else {
            return false;
        };
        if d.uri.as_deref().is_some_and(|u| u != target) {
            let dir = |u: &str| {
                let p = uri_to_path(u);
                p.rsplit_once('/')
                    .map(|(d, _)| d.to_owned())
                    .unwrap_or_default()
            };
            let old = d.uri.as_deref().map(dir);
            ide_command::source_path::rebase(&mut d.doc, old.as_deref(), &dir(&target));
        }
        // The XMP packet as legacy 5.5 keeps it (when the host has a clock).
        if let Some(now) = s.host.publish_options().publish_time {
            publishing::update_xmp(d, &target, &now);
        }
        let mut files = if d.doc.scenes().any(|t| t.href_data_bindings_file.is_some()) {
            // Bindings of components deleted since aren't saved.
            let mut doc = d.doc.clone();
            ide_command::databinding::drop_dead_bindings(&mut doc);
            doc.save()
        } else {
            d.doc.save()
        };
        let path = uri_to_path(&target);
        let file = path.rsplit('/').next().unwrap_or(&path);
        files.rename_marker(file.rsplit_once('.').map_or(file, |(stem, _)| stem));
        // `…/name/name.xfl`: an uncompressed document, its files in that folder (no `mimetype`), as
        // legacy 5.5 saves one.
        let ok = if target.to_ascii_lowercase().ends_with(".xfl") {
            let dir = target.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
            s.host.create_folder(&dir);
            let mut ok = true;
            for (k, v) in &files.files {
                if k == "mimetype" {
                    continue;
                }
                if let Some((sub, _)) = k.rsplit_once('/') {
                    s.host.create_folder(&format!("{dir}/{sub}"));
                }
                ok &= s.host.write(&format!("{dir}/{k}"), v, false);
            }
            ok
        } else {
            let bytes = files.to_zip(ide_xfl::zip::DosTime::default());
            s.host.write(&target, &bytes, false)
        };
        // The Strings panel's XLIFF files beside it, as the app writes them on saving.
        if ok && let Some(t) = d.state.strings.as_ref().filter(|t| !t.rows.is_empty()) {
            let set = ide_command::strings::Settings::of(&d.doc);
            let source = set
                .default
                .as_deref()
                .map_or("en", ide_command::strings::code)
                .to_owned();
            for code in set.codes() {
                let u = edit::strings_uri(&target, &code);
                if let Some((dir, _)) = u.rsplit_once('/') {
                    s.host.create_folder(dir);
                }
                let x = ide_command::strings::xliff(t, &code, file, &source);
                s.host.write(&u, x.as_bytes(), false);
            }
        }
        if ok {
            // Saved under a name: the document has the file's name now, as in legacy 5.5.
            d.name = file.to_owned();
            d.uri = Some(target);
            d.saved = Some(true);
            d.modified = false;
            d.converted = false;
        }
        ok
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// `__saveTemplate(doc, name, category, description)`: File ▸ Save as Template… (a
/// SplashCraft extension, jsfl-gaps A22): the settings folder's
/// `Templates/<category>/<name>.fla`, `templateDescription` set; the document stays as it is.
fn host_save_template(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    let name = arg_string(args, 1, ctx)?;
    let category = arg_string(args, 2, ctx)?;
    let description = arg_string(args, 3, ctx)?;
    let bad = |s: &str| {
        let s = s.trim();
        s.is_empty() || s == "undefined" || s.contains(['/', '\\']) || s == "." || s == ".."
    };
    if bad(&name) || bad(&category) {
        return Ok(JsValue::from(false));
    }
    let description = if description == "undefined" {
        String::new()
    } else {
        description
    };
    let ok = with_state(|s| {
        let Some(Some(d)) = s.docs.get(i) else {
            return false;
        };
        let Some(config) = s.host.config_uri() else {
            return false;
        };
        let enc = |x: &str| x.trim().replace(' ', "%20");
        let dir = format!("{config}Templates/{}", enc(&category));
        let mut doc = d.doc.clone();
        doc.dom.template_description = (!description.is_empty()).then(|| description.clone());
        let mut files = doc.save();
        files.rename_marker(name.trim());
        let bytes = files.to_zip(ide_xfl::zip::DosTime::default());
        s.host.create_folder(&format!("{config}Templates"));
        s.host.create_folder(&dir);
        s.host
            .write(&format!("{dir}/{}.fla", enc(&name)), &bytes, false)
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// `__fontInstalled(name)`: whether the machine has the font (a family, a face's full or
/// PostScript name); device fonts (`_sans` …) always.
fn host_font_installed(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let name = arg_string(args, 0, ctx)?;
    let has = name.starts_with('_')
        || with_state(|s| {
            s.fonts
                .as_ref()
                .is_some_and(|f| f.find(&name, false, false).is_some())
        })
        .unwrap_or(false);
    Ok(JsValue::from(has))
}

/// `__installedPlayers()`: `fl.installedPlayers` as JSON, Publish Settings' player list with legacy
/// 5.5's values: name, version (its `<ExternalPlayer>`, else the SWF version), ActionScript
/// versions, default stage size.
fn host_installed_players(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let list: Vec<serde_json::Value> = ide_command::publish_settings::PLAYERS
        .iter()
        .map(|p| {
            let (w, h) = match p.external {
                "PFI1_0" => (320, 480),
                "android_0" => (480, 800),
                e if e.starts_with("FlashLite") => (240, 320),
                _ => (550, 400),
            };
            // The Lite players report wider ActionScript ranges here than Publish
            // Settings offers them (1.0–2.0; 4.0: 1.0–3.0).
            let (min_as, max_as) = match p.external {
                "FlashLite40" => (1, 3),
                e if e.starts_with("FlashLite") => (1, 2),
                _ => (
                    p.scripts.first().copied().unwrap_or(1),
                    p.scripts.last().copied().unwrap_or(1),
                ),
            };
            serde_json::json!({
                "name": p.label,
                "version": if p.external.is_empty() { p.version.to_string() } else { p.external.to_owned() },
                "minASVersion": min_as,
                "maxASVersion": max_as,
                "stageWidth": w,
                "stageHeight": h,
            })
        })
        .collect();
    Ok(JsValue::from(JsString::from(
        serde_json::Value::from(list).to_string().as_str(),
    )))
}

/// `__appRequest(json)`: a request for the app ([`AppRequest`]): `{copy}`, `{script, kind,
/// class}`, `{closePlayers}`, `{playback}` or `{quit}`.
fn host_app_request(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let text = args
        .first()
        .map(|v| v.to_string(ctx))
        .transpose()?
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let str_of = |k: &str| v[k].as_str().map(str::to_owned);
    let r = if let Some(t) = str_of("copy") {
        Some(AppRequest::CopyText(t))
    } else if v.get("kind").is_some() {
        Some(AppRequest::OpenScript {
            uri: str_of("script"),
            kind: str_of("kind").unwrap_or_else(|| "AS".into()),
            class: str_of("class"),
        })
    } else if v["closePlayers"].as_bool() == Some(true) {
        Some(AppRequest::ClosePlayers)
    } else if let Some(ask) = v["quit"].as_bool() {
        Some(AppRequest::Quit(ask))
    } else {
        v["playback"].as_bool().map(AppRequest::Playback)
    };
    if let Some(r) = r {
        with_state(|s| s.requests.push(r));
    }
    Ok(JsValue::undefined())
}

/// `__canRevert(doc)`: whether it has a file and changed since it was opened, saved or reverted.
fn host_can_revert(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args
        .first()
        .map(|v| v.to_number(ctx))
        .transpose()?
        .unwrap_or(0.0) as usize;
    let r = with_state(|s| matches!(s.docs.get(i), Some(Some(d)) if d.modified && d.uri.is_some()))
        .unwrap_or(false);
    Ok(JsValue::from(r))
}

/// `__docURI(doc)`: the document's file (`document.pathURI`), undefined before it has one.
fn host_doc_uri(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    Ok(
        match with_state(|s| s.docs.get(i).and_then(|d| d.as_ref()?.uri.clone())).flatten() {
            Some(u) => JsValue::from(JsString::from(u.as_str())),
            None => JsValue::undefined(),
        },
    )
}

/// An editing method (see [`edit`]): `__edit(doc, requestJson)` returns the method's result
/// as JSON, or throws its error.
fn host_edit(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    let req: serde_json::Value =
        serde_json::from_str(&arg_string(args, 1, ctx)?).unwrap_or_default();
    let r = with_state(|s| {
        // Publishing's settings, for the calls that publish (convertToCompiledClip).
        let publish = (req["op"].as_str() == Some("convertToCompiledClip")).then(|| {
            let fla = match s.docs.get(i) {
                Some(Some(d)) => d.uri.as_deref().map(uri_to_path),
                _ => None,
            };
            publishing::options(s, fla.as_deref())
        });
        // Copied frames, layers and motions follow the script from document to document.
        if let Some(from) = s.clips_in.filter(|&f| f != i)
            && s.docs.get(i).is_some_and(Option::is_some)
            && let Some(mut had) = s
                .docs
                .get(from)
                .and_then(|d| Some(d.as_ref()?.state.clone()))
            && let Some(Some(d)) = s.docs.get_mut(i)
        {
            d.state.take_clips(&mut had);
        }
        if s.docs.get(i).is_some_and(Option::is_some) {
            s.clips_in = Some(i);
        }
        match s.docs.get_mut(i) {
            Some(Some(d)) => {
                let host = &mut s.host;
                let mut read = |u: &str| host.read(u);
                let clipboard = &mut s.clipboard;
                let clipboard_doc = &mut s.clipboard_doc;
                let clipboard_home = &mut s.clipboard_home;
                let clip_armature = &mut s.clip_armature;
                let library_clip = &mut s.library_clip;
                let output = &mut s.output;
                // What armatures and shape tweens were before.
                let watched = ide_command::ik_follow::watched(&d.doc) || clip_armature.is_some();
                let before = watched.then(|| d.doc.clone());
                let mut env = edit::Env {
                    output,
                    doc_uri: d.uri.as_deref(),
                    clipboard,
                    clipboard_doc,
                    doc_index: i,
                    clipboard_home,
                    clip_armature,
                    library_clip,
                    fonts: s.fonts.as_deref(),
                    toolbar: &mut s.toolbar,
                    read: &mut read,
                    publish,
                };
                let (r, changes) = edit::logged(|| {
                    let r = edit::edit(&mut d.doc, &mut d.state, &req, &mut env);
                    // A symbol put inside itself: nothing is, the Output panel says so and the
                    // script goes on (legacy 5.5).
                    let nested = ide_command::Error::Nested.to_string();
                    let r = match r {
                        Err(e) if e == nested => {
                            env.output.push_str(&format!("{nested}\n"));
                            Ok(match req["op"].as_str() {
                                Some("addItemToDocument") => serde_json::json!(true),
                                _ => serde_json::Value::Null,
                            })
                        }
                        r => r,
                    };
                    if let Some(old) = &before {
                        edit::settle(old, &mut d.doc, &d.state, r.is_ok())?;
                    }
                    r
                });
                // (File Info changes without a step.)
                let info = req["op"].as_str() == Some("setMetadata")
                    && matches!(r, Ok(serde_json::Value::Bool(true)));
                if !changes.is_empty() || info {
                    d.modified = true;
                    if let Some(clean) = &mut d.saved {
                        *clean = false;
                    }
                }
                if let Some(log) = &mut d.log {
                    let call = req["jsfl"].as_str().map(str::to_owned);
                    let jsfl = log.pending.take().zip(call).map(|(p, c)| p + &c + "\n");
                    if changes.is_empty() {
                        log.pending = jsfl;
                    } else {
                        let (mut cmds, mut invs): (Vec<_>, Vec<_>) = changes.into_iter().unzip();
                        invs.reverse();
                        let one = |mut l: Vec<ide_command::Command>| {
                            if l.len() == 1 {
                                l.pop().unwrap()
                            } else {
                                ide_command::Command::Batch(l)
                            }
                        };
                        let op = req["step"].as_str().or(req["op"].as_str());
                        let step = ScriptStep {
                            document: d.name.clone(),
                            index: i,
                            label: labels::step_label(op.unwrap_or(""), &req["args"]),
                            // A call that failed part way doesn't replay as it went.
                            jsfl: jsfl.filter(|_| r.is_ok()),
                            command: one(std::mem::take(&mut cmds)),
                            inverse: one(invs),
                        };
                        // The next edit of a method made of several: part of its step.
                        let number = req["stepNumber"].as_u64();
                        match log.steps.last_mut() {
                            Some(last) if number.is_some() && log.number == number => {
                                let none = || ide_command::Command::Batch(Vec::new());
                                last.jsfl = last.jsfl.take().zip(step.jsfl).map(|(a, b)| a + &b);
                                let was = std::mem::replace(&mut last.command, none());
                                last.command = one(vec![was, step.command]);
                                let was = std::mem::replace(&mut last.inverse, none());
                                last.inverse = one(vec![step.inverse, was]);
                            }
                            _ => log.steps.push(step),
                        }
                        log.number = number;
                        log.pending = Some(String::new());
                    }
                }
                r
            }
            _ => Err("the document is closed".into()),
        }
    })
    .unwrap_or_else(|| Err("no script is running".into()));
    match r {
        Ok(v) => Ok(JsValue::from(JsString::from(v.to_string().as_str()))),
        Err(e) => Err(boa_engine::JsError::from_opaque(JsValue::from(
            JsString::from(e.as_str()),
        ))),
    }
}

/// A document's editing state (current layer and frame, selection) as JSON.
fn host_state(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize;
    let json = with_state(|s| match s.docs.get(i) {
        Some(Some(d)) => d.state.to_json(&d.doc).to_string(),
        _ => "null".into(),
    })
    .unwrap_or_else(|| "null".into());
    Ok(JsValue::from(JsString::from(json.as_str())))
}

const PRELUDE: &str = include_str!("prelude.js");
/// `XML` and `XMLList` (E4X), which the rewrite in [`e4x`] targets.
const E4X: &str = include_str!("e4x.js");

/// A native function the prelude calls.
type Native = fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>;

/// Source-level differences between SpiderMonkey 1.6 (JSFL) and a modern engine, fixed
/// before Boa sees the script (the start of the JSFL front end, PLAN §12a): U+2028 and
/// U+2029 are line terminators today, but JSFL scripts put them raw inside regular
/// expressions and strings, so they become `\u2028` and `\u2029` escapes.
pub fn preprocess(src: &str) -> String {
    src.replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Runs a JSFL script with `host` for files. Documents it opens live for the run.
pub fn run(script: &str, host: Box<dyn Host>) -> Outcome {
    run_with_fonts(script, host, None)
}

/// [`run`], with the machine's fonts (text faces are reported by family, as legacy 5.5 does).
pub fn run_with_fonts(
    script: &str,
    host: Box<dyn Host>,
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
) -> Outcome {
    run_with_documents(script, host, fonts, Vec::new())
}

/// [`run_with_fonts`], with documents already open (named), the last one current, as when a
/// script runs inside the app.
pub fn run_with_documents(
    script: &str,
    host: Box<dyn Host>,
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
    open: Vec<(String, ide_model::Document)>,
) -> Outcome {
    run_with_toolbar(script, host, fonts, open, edit::Toolbar::default())
}

/// [`run_with_documents`], each document with the file it was opened from or saved to (a
/// `file:///` URI), for `document.path`, `save`, `revert` and `publish`.
pub fn run_with_files(
    script: &str,
    host: Box<dyn Host>,
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
    open: Vec<(String, ide_model::Document, Option<String>)>,
) -> Outcome {
    let uris: Vec<Option<String>> = open.iter().map(|(_, _, u)| u.clone()).collect();
    let open = open.into_iter().map(|(n, d, _)| (n, d)).collect();
    let mut engine = Engine::new(host, fonts, open, edit::Toolbar::default());
    engine.set_uris(&uris);
    let r = engine.eval_string(script);
    let mut out = engine.finish();
    match r {
        Ok(v) => out.result = Some(v),
        Err(e) => out.error = Some(e),
    }
    out
}

/// [`run_with_documents`] with the app's Tools panel: its fill and stroke colours and its
/// Text tool's settings.
pub fn run_with_toolbar(
    script: &str,
    host: Box<dyn Host>,
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
    open: Vec<(String, ide_model::Document)>,
    toolbar: edit::Toolbar,
) -> Outcome {
    run_at(script, host, fonts, open, toolbar, None)
}

/// [`run_with_toolbar`], the last document starting where the app is (`start`: its
/// timeline, layer, frame and selection).
pub fn run_at(
    script: &str,
    host: Box<dyn Host>,
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
    open: Vec<(String, ide_model::Document)>,
    toolbar: edit::Toolbar,
    start: Option<edit::Start>,
) -> Outcome {
    let mut engine = Engine::new(host, fonts, open, toolbar);
    if let Some(start) = start {
        engine.start_at(start);
    }
    let r = engine.eval_string(script);
    let mut out = engine.finish();
    match r {
        Ok(v) => out.result = Some(v),
        Err(e) => out.error = Some(e),
    }
    out
}

/// `script` as the engine runs it: E4X and all rewritten.
fn javascript(script: &str) -> Result<String, String> {
    if nesting(script) > MOST_NESTED {
        return Err(format!(
            "SyntaxError: brackets more than {MOST_NESTED} deep in each other"
        ));
    }
    Ok(e4x::rewrite_add(&e4x::rewrite(&preprocess(script))?))
}

/// Brackets in brackets a script may have: the parser takes some 50 kB of stack for each, and
/// a stack overflow would end the program.
const MOST_NESTED: usize = 1000;

/// How deep the brackets of `script` go, strings and comments aside.
fn nesting(script: &str) -> usize {
    let (mut depth, mut most) = (0_usize, 0);
    let mut it = script.bytes().peekable();
    while let Some(c) = it.next() {
        match c {
            b'(' | b'[' | b'{' => {
                depth += 1;
                most = most.max(depth);
            }
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b'"' | b'\'' => {
                while let Some(d) = it.next().filter(|d| *d != c && *d != b'\n') {
                    if d == b'\\' {
                        it.next();
                    }
                }
            }
            b'/' if it.peek() == Some(&b'/') => {
                it.by_ref().find(|d| matches!(d, b'\n' | b'\r'));
            }
            b'/' if it.peek() == Some(&b'*') => {
                it.next();
                while let Some(d) = it.next() {
                    if d == b'*' && it.peek() == Some(&b'/') {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    most
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("broken", &self.broken)
            .finish_non_exhaustive()
    }
}

/// A JSFL engine that lives across calls (an extensible tool's script, whose globals
/// last between mouse events): the script's context and the documents it works on. Its
/// state is swapped into the thread's slot only while it runs, so engines (and one-off
/// runs) on the same thread don't disturb each other.
pub struct Engine {
    ctx: Context,
    state: Option<State>,
    /// Set if the engine could not start (its natives or prelude failed).
    broken: Option<String>,
}

impl Engine {
    /// The last document as the app has it (its timeline, layer, frame and selection).
    pub fn start_at(&mut self, start: edit::Start) {
        self.set_uris(&start.uris);
        let Some(s) = self.state.as_mut() else { return };
        let i = start
            .doc
            .filter(|&i| i < s.docs.len())
            .unwrap_or(s.docs.len().saturating_sub(1));
        s.current = Some(i);
        if let Some(Some(d)) = s.docs.get_mut(i) {
            d.uri = start.uri.clone();
            d.state = edit::DocState::at(&d.doc, start);
        }
        // The prelude picked the last one before the start was known.
        self.enter(|ctx| {
            let _ = ctx.eval(Source::from_bytes("fl.__resync();"));
        });
        self.mark_places();
    }

    /// The other documents' files (`file:///` URIs, by place), for `document.save` and
    /// the like.
    pub fn set_uris(&mut self, uris: &[Option<String>]) {
        if let Some(s) = self.state.as_mut() {
            for (d, u) in s.docs.iter_mut().zip(uris) {
                if let (Some(d), Some(u)) = (d, u) {
                    d.uri = Some(u.clone());
                }
            }
        }
    }

    /// An engine with `open` documents (the last current), as [`run_with_toolbar`] starts.
    pub fn new(
        host: Box<dyn Host>,
        fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
        open: Vec<(String, ide_model::Document)>,
        toolbar: edit::Toolbar,
    ) -> Self {
        let given = open.len();
        let state = State {
            host,
            fonts,
            docs: Self::logged(open),
            output: String::new(),
            output_cleared: false,
            untitled: 0,
            toolbar,
            dialogs: Vec::new(),
            tool: tool::ToolState::default(),
            compiler: Vec::new(),
            clipboard: Vec::new(),
            clipboard_doc: None,
            clipboard_home: None,
            clip_armature: None,
            clips_in: None,
            requests: Vec::new(),
            library_clip: None,
            given,
            current: None,
            places: Vec::new(),
            engine: events::engine(),
            sent: Default::default(),
        };
        let mut ctx = Context::default();
        // Boa 0.21 (and 0.22) leaves a called function's values on its value stack when an
        // exception thrown inside the call is caught outside it (`handle_throw` pops the
        // frames without truncating the stack), so scripts that catch errors in a loop hit
        // the default limit of 10,240 values. The stack is on the heap: allow 16M values.
        ctx.runtime_limits_mut().set_stack_size_limit(1 << 24);
        let mut engine = Self {
            ctx,
            state: Some(state),
            broken: None,
        };
        let broken = engine.enter(|ctx| {
            let natives: [(&str, usize, Native); 68] = [
                ("__saveTemplate", 4, host_save_template),
                ("__behavior", 2, panels::host_behavior),
                ("__toolOption", 2, panels::host_tool_option),
                ("__swfPanels", 0, swf_panel::host_swf_panels),
                ("__swfPanelCall", 2, swf_panel::host_swf_panel_call),
                ("__swfPanelFocus", 1, swf_panel::host_swf_panel_focus),
                ("__listFolder", 2, files::host_list_folder),
                ("__remove", 1, files::host_remove),
                ("__copy", 2, files::host_copy),
                ("__fileInfo", 1, files::host_file_info),
                ("__uriToPath", 1, files::host_uri_to_path),
                ("__pathToUri", 1, files::host_path_to_uri),
                ("__scriptURI", 0, files::host_script_uri),
                ("__browse", 2, files::host_browse),
                ("__profile", 2, publishing::host_profile),
                ("__revert", 1, publishing::host_revert),
                ("__publish", 1, publishing::host_publish),
                ("__exportSWF", 2, publishing::host_export_swf),
                ("__testMovie", 2, publishing::host_test_movie),
                ("__exportPNG", 3, publishing::host_export_png),
                ("__exportFLV", 3, publishing::host_export_flv),
                ("__exportSWC", 3, publishing::host_export_swc),
                ("__exportSymbolSWF", 3, publishing::host_export_symbol_swf),
                ("__compilerErrors", 0, publishing::host_compiler_errors),
                (
                    "__clearCompilerErrors",
                    0,
                    publishing::host_clear_compiler_errors,
                ),
                ("__configURI", 0, host_config_uri),
                ("__builtinPreset", 1, host_builtin_preset),
                ("__geometry", 2, host_geometry),
                ("__tools", 2, tool::host_tools),
                ("__draw", 2, tool::host_draw),
                ("__xmlPanel", 2, host_xml_panel),
                ("__xmlui", 3, host_xmlui),
                ("__xmlParse", 1, host_xml_parse),
                ("__read", 1, host_read),
                ("__write", 3, host_write),
                ("__exists", 1, host_exists),
                ("__createFolder", 1, host_create_folder),
                ("__trace", 1, host_trace),
                ("__clearOutput", 0, host_clear_output),
                ("__output", 0, host_output),
                ("__open", 1, host_open),
                ("__snapshot", 2, host_snapshot),
                ("__symbolTimeline", 3, host_symbol_timeline),
                ("__forget", 1, host_forget),
                ("__close", 1, host_close),
                ("__preloaded", 0, host_preloaded),
                ("__currentPreloaded", 0, host_current_preloaded),
                ("__create", 0, host_create),
                ("__save", 2, host_save),
                ("__docURI", 1, host_doc_uri),
                ("__canRevert", 1, host_can_revert),
                ("__appRequest", 1, host_app_request),
                ("__fontInstalled", 1, host_font_installed),
                ("__setAttributes", 2, files::host_set_attributes),
                ("__exportItem", 4, publishing::host_export_item),
                ("__installedPlayers", 0, host_installed_players),
                ("__appSetting", 2, panels::host_app_setting),
                ("__edit", 2, host_edit),
                ("__state", 1, host_state),
                ("__listen", 1, events::host_listen),
                ("__unlisten", 2, events::host_unlisten),
                ("__listening", 1, events::host_listening),
                ("__disassembleSWF", 2, swf_code::host_disassemble),
                ("__assemble", 3, swf_code::host_assemble),
                ("__decompileSWF", 1, swf_code::host_decompile),
                ("__swfContents", 1, swf_code::host_swf_contents),
                ("__exportSWFContents", 3, swf_code::host_export_contents),
                ("__convertWASM", 4, swf_code::host_convert_wasm),
            ];
            for (name, n, f) in natives {
                if let Err(e) = ctx.register_global_callable(
                    JsString::from(name),
                    n,
                    NativeFunction::from_fn_ptr(f),
                ) {
                    return Some(e.to_string());
                }
            }
            if let Err(e) = ctx.eval(Source::from_bytes(E4X)) {
                return Some(format!("e4x: {e}"));
            }
            if let Err(e) = ctx.eval(Source::from_bytes(PRELUDE)) {
                return Some(format!("prelude: {e}"));
            }
            None
        });
        engine.broken = broken;
        engine.mark_places();
        engine
    }

    /// The engine's number, for [`events::listens`].
    pub fn id(&self) -> u64 {
        self.state.as_ref().map_or(0, |s| s.engine)
    }

    /// Where the documents are now is where the script starts from ([`Outcome::places`]).
    fn mark_places(&mut self) {
        if let Some(s) = &mut self.state {
            s.places = s.docs.iter().flatten().map(|d| d.place()).collect();
        }
    }

    /// Before [`Self::fire`]: the application's documents (`None`: as the engine has them),
    /// where it is in the current one, its Tools panel and the pointer on the stage.
    pub fn follow(
        &mut self,
        open: Option<Vec<(String, ide_model::Document)>>,
        start: Option<edit::Start>,
        toolbar: edit::Toolbar,
        pen: Option<(f64, f64)>,
    ) {
        self.set_toolbar(toolbar);
        if let (Some(s), Some(pen)) = (&mut self.state, pen) {
            s.tool.input.pen_loc = pen;
        }
        let whole = open.is_some();
        if let Some(open) = open {
            let given = open.len();
            let docs = Self::logged(open);
            if let Some(s) = &mut self.state {
                s.given = given;
                s.docs = docs;
                s.current = None;
            }
        }
        let i = start.as_ref().and_then(|s| s.doc);
        let same = !whole
            && self.state.as_ref().is_some_and(|s| {
                i.is_some()
                    && s.current == i
                    && i.and_then(|i| s.docs.get(i)?.as_ref())
                        .zip(start.as_ref())
                        .is_some_and(|(d, st)| {
                            Some(&d.state.timeline) == st.timeline.as_ref()
                                && d.state.scene == st.scene
                                && d.state.group == st.group
                        })
            });
        match start {
            // Only the playhead, the layer and the selection moved: read as they are asked for.
            Some(st) if same => {
                if let Some(Some(d)) =
                    i.and_then(|i| self.state.as_mut().and_then(|s| s.docs.get_mut(i)))
                {
                    d.state.layer = st.layer;
                    d.state.frame = st.frame;
                    d.state.selection = st.selection;
                    d.uri = st.uri;
                }
            }
            Some(st) => self.start_at(st),
            None => {
                let _ = self.enter(|ctx| ctx.eval(Source::from_bytes("fl.__resync();")));
            }
        }
        self.mark_places();
    }

    /// [`Self::outcome`] after listeners were called: with nothing changed in them the engine
    /// keeps its documents ([`Outcome::given`] is empty then), for the next
    /// [`Self::follow`] without any.
    pub fn heard(&mut self) -> Outcome {
        let Some(s) = &mut self.state else {
            return Outcome::default();
        };
        let same = s.docs.len() == s.given
            && s.docs.iter().all(|d| {
                d.as_ref().is_some_and(|d| {
                    d.saved.is_none() && d.log.as_ref().is_none_or(|l| l.steps.is_empty())
                })
            });
        if !same {
            return self.outcome();
        }
        let before = std::mem::take(&mut s.places);
        let places = (s.docs.iter().flatten().enumerate())
            .map(|(i, d)| Some(d.place()).filter(|p| before.get(i) != Some(p)))
            .collect();
        Outcome {
            output: std::mem::take(&mut s.output),
            output_cleared: std::mem::take(&mut s.output_cleared),
            places,
            toolbar: Some(s.toolbar.clone()),
            requests: std::mem::take(&mut s.requests),
            ..Default::default()
        }
    }

    /// Calls the listeners of `event`; their errors are dropped, as in legacy 5.5.
    pub fn fire(&mut self, event: &str) {
        if self.broken.is_none() {
            let js = format!("fl.__fire({});", serde_json::Value::from(event));
            let _ = self.enter(|ctx| ctx.eval(Source::from_bytes(&js)));
        }
    }

    fn logged(open: Vec<(String, ide_model::Document)>) -> Vec<Option<OpenDoc>> {
        open.into_iter()
            .map(|(name, doc)| {
                let mut d = OpenDoc::new(name, doc);
                d.log = Some(StepLog {
                    steps: Vec::new(),
                    pending: Some(String::new()),
                    number: None,
                });
                Some(d)
            })
            .collect()
    }

    /// Runs `f` with this engine's state in the thread's slot.
    fn enter<T>(&mut self, f: impl FnOnce(&mut Context) -> T) -> T {
        let saved = STATE.with(|s| s.replace(self.state.take()));
        let r = f(&mut self.ctx);
        self.state = STATE.with(|s| s.replace(saved));
        r
    }

    /// Runs a script (E4X and all) in the engine's context.
    pub fn eval(&mut self, script: &str) -> Result<(), String> {
        if let Some(e) = &self.broken {
            return Err(e.clone());
        }
        let js = javascript(script)?;
        self.enter(|ctx| {
            ctx.eval(Source::from_bytes(&js))
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }

    /// Runs `script`, returning its value as a string (`String(value)`).
    pub fn eval_string(&mut self, script: &str) -> Result<String, String> {
        if let Some(e) = &self.broken {
            return Err(e.clone());
        }
        let js = javascript(script)?;
        self.enter(|ctx| {
            let v = ctx
                .eval(Source::from_bytes(&js))
                .map_err(|e| e.to_string())?;
            v.to_string(ctx)
                .map(|s| s.to_std_string_escaped())
                .map_err(|e| e.to_string())
        })
    }

    /// Calls the script's global function `name` with JSON arguments, if it has one;
    /// returns whether it did.
    pub fn call(&mut self, name: &str, args: &[serde_json::Value]) -> Result<bool, String> {
        let list = args
            .iter()
            .map(|a| a.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let js = format!("(typeof {name} === \"function\") ? ({name}({list}), true) : false");
        if let Some(e) = &self.broken {
            return Err(e.clone());
        }
        self.enter(|ctx| {
            ctx.eval(Source::from_bytes(&js))
                .map(|v| v.to_boolean())
                .map_err(|e| e.to_string())
        })
    }

    /// The documents the engine works on are now `open` (the host's, after its own edits).
    pub fn set_documents(&mut self, open: Vec<(String, ide_model::Document)>) {
        let given = open.len();
        let docs = Self::logged(open);
        if let Some(s) = &mut self.state {
            s.given = given;
            s.docs = docs;
        }
        // The script's document objects follow.
        if self.broken.is_none() {
            let _ = self.enter(|ctx| ctx.eval(Source::from_bytes("fl.__resync();")));
        }
    }

    /// The Tools panel's colours and Text tool, as the host now has them.
    pub fn set_toolbar(&mut self, toolbar: edit::Toolbar) {
        if let Some(s) = &mut self.state {
            s.toolbar = toolbar;
        }
    }

    /// Where document `index` is being edited: its timeline, layer and frame (as the
    /// host's playhead and selected layer are).
    pub fn set_position(
        &mut self,
        index: usize,
        timeline: ide_model::TimelineRef,
        layer: usize,
        frame: u32,
    ) {
        if let Some(Some(d)) = self.state.as_mut().and_then(|s| s.docs.get_mut(index)) {
            d.state.timeline = timeline;
            d.state.layer = layer;
            d.state.frame = frame;
        }
    }

    /// The output and the documents' History steps since the last call to this, the
    /// documents as they now are (cloned, when there are steps) and the engine left
    /// running.
    pub fn take(&mut self) -> Outcome {
        let Some(s) = &mut self.state else {
            return Outcome::default();
        };
        let mut steps = Vec::new();
        for d in s.docs.iter_mut().flatten() {
            if let Some(l) = &mut d.log {
                steps.append(&mut l.steps);
            }
        }
        // The documents only when something changed (dragging calls this often).
        let documents = if steps.is_empty() {
            Vec::new()
        } else {
            s.docs
                .iter()
                .flatten()
                .map(|d| (d.name.clone(), d.doc.clone()))
                .collect()
        };
        Outcome {
            output: std::mem::take(&mut s.output),
            output_cleared: std::mem::take(&mut s.output_cleared),
            error: None,
            documents,
            steps,
            requests: std::mem::take(&mut s.requests),
            ..Default::default()
        }
    }

    /// The tool state (an extensible tool's settings, input and drawing).
    pub fn tool(&mut self) -> Option<&mut tool::ToolState> {
        self.state.as_mut().map(|s| &mut s.tool)
    }

    /// Sets `fl.tools.activeTool[variable]` (a tool option's value).
    pub fn set_tool_option(
        &mut self,
        variable: &str,
        value: &tool::OptionValue,
    ) -> Result<(), String> {
        let js = format!(
            "fl.tools.activeTool[{}] = {};",
            serde_json::to_string(variable).unwrap_or_default(),
            value.to_json()
        );
        self.eval(&js)
    }

    /// Ends the engine: its output, documents and steps.
    pub fn finish(mut self) -> Outcome {
        self.outcome()
    }

    /// [`Self::finish`], the engine left running without documents (for [`Self::follow`] to
    /// give it some).
    pub fn outcome(&mut self) -> Outcome {
        let Some(st) = &mut self.state else {
            return Outcome {
                error: self.broken.clone(),
                ..Default::default()
            };
        };
        let before = std::mem::take(&mut st.places);
        let mut steps = Vec::new();
        let mut documents = Vec::new();
        let mut given = Vec::new();
        let mut saved = Vec::new();
        let mut groups = Vec::new();
        let mut places = Vec::new();
        let mut opened = Vec::new();
        for (i, d) in std::mem::take(&mut st.docs).into_iter().enumerate() {
            let Some(d) = d else {
                if i < st.given {
                    given.push(None);
                    saved.push(None);
                    groups.push(None);
                    places.push(None);
                }
                continue;
            };
            let place = d.place();
            let did = d.log.map(|l| l.steps).unwrap_or_default();
            let moved = !did.is_empty() || before.get(i) != Some(&place);
            steps.extend(did);
            if i < st.given {
                given.push(Some(d.doc.clone()));
                saved.push(d.saved.zip(d.uri.clone()).map(|(c, u)| (u, c)));
                groups.push(d.state.group.clone());
                places.push(moved.then_some(place));
            } else {
                opened.push((d.name.clone(), d.doc.clone(), d.uri.clone()));
            }
            documents.push((d.name, d.doc));
        }
        Outcome {
            output: std::mem::take(&mut st.output),
            output_cleared: std::mem::take(&mut st.output_cleared),
            error: self.broken.clone(),
            result: None,
            documents,
            steps,
            given,
            saved,
            groups,
            places,
            opened,
            toolbar: Some(st.toolbar.clone()),
            requests: std::mem::take(&mut st.requests),
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        events::forget(self.id());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mem(std::collections::HashMap<String, Vec<u8>>);

    impl Host for Mem {
        fn read(&mut self, uri: &str) -> Option<Vec<u8>> {
            self.0.get(uri).cloned()
        }
        fn write(&mut self, uri: &str, data: &[u8], append: bool) -> bool {
            let e = self.0.entry(uri.to_owned()).or_default();
            if !append {
                e.clear();
            }
            e.extend_from_slice(data);
            true
        }
        fn exists(&mut self, uri: &str) -> bool {
            self.0.contains_key(uri)
        }
        fn create_folder(&mut self, _: &str) -> bool {
            true
        }
    }

    /// A host answering dialogs from a script of events, recording each dialog it shows.
    struct Scripted {
        events: std::collections::VecDeque<xmlui::Event>,
        shown: std::rc::Rc<RefCell<Vec<xmlui::Dialog>>>,
        files: Mem,
    }

    impl Host for Scripted {
        fn read(&mut self, uri: &str) -> Option<Vec<u8>> {
            self.files.read(uri)
        }
        fn write(&mut self, uri: &str, data: &[u8], append: bool) -> bool {
            self.files.write(uri, data, append)
        }
        fn exists(&mut self, uri: &str) -> bool {
            self.files.exists(uri)
        }
        fn create_folder(&mut self, uri: &str) -> bool {
            self.files.create_folder(uri)
        }
        fn dialog(&mut self, d: &xmlui::Dialog) -> xmlui::Event {
            self.shown.borrow_mut().push(d.clone());
            self.events.pop_front().unwrap_or(xmlui::Event::Cancel)
        }
    }

    /// XMLUI: the dialog's values come back as strings with `dismiss`; button handlers run
    /// with fl.xmlui between the user's events (and can close the dialog); onload and
    /// <script> run first; a host without a UI cancels.
    #[test]
    fn xmlui_dialogs() {
        use std::collections::BTreeMap;
        use xmlui::Event;
        let xml = r#"<dialog title="Grid" buttons="accept, cancel" onload="init()">
            <script>function init() { fl.xmlui.setControlItemElements("kind", [{label: "A", value: "a"}, {label: "B", value: "b"}]); }
            function dbl() { fl.xmlui.set("n", Number(fl.xmlui.get("n")) * 2); fl.xmlui.setEnabled("go", false); }</script>
            <textbox id="n" value="1"/>
            <checkbox id="snap" label="Snap" checked="false"/>
            <menulist id="kind"><menupop/></menulist>
            <button id="go" label="Double" oncommand="dbl()"/>
            <button id="done" label="Done" oncommand="fl.xmlui.accept()"/>
        </dialog>"#;
        let mut files = Mem::default();
        files
            .0
            .insert("file:///d.xml".into(), xml.as_bytes().to_vec());
        let shown = std::rc::Rc::new(RefCell::new(Vec::new()));
        let vals = |kv: &[(&str, &str)]| -> BTreeMap<String, String> {
            kv.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect()
        };
        let host = Scripted {
            events: [
                Event::Command("go".into(), vals(&[("n", "5"), ("snap", "true")])),
                Event::Accept(vals(&[("kind", "b")])),
                Event::Command("done".into(), BTreeMap::new()),
                Event::Cancel,
            ]
            .into(),
            shown: shown.clone(),
            files,
        };
        let out = run(
            "function show(r) { var k = []; for (var p in r) k.push(p + '=' + r[p]); k.sort(); fl.trace(k.join(' ')); }\n\
             show(fl.getDocumentDOM ? fl.xmlPanel('file:///d.xml') : null);\n\
             show(fl.xmlPanel('file:///d.xml'));\n\
             show(fl.xmlPanelFromString('<dialog><property id=\"p\" value=\"v\"/></dialog>'));\n\
             try { fl.xmlui.get('n'); } catch (e) { fl.trace('no dialog: ' + e); }",
            Box::new(host),
        );
        assert_eq!(out.error, None, "{}", out.output);
        let lines: Vec<&str> = out.output.lines().collect();
        assert_eq!(lines[0], "dismiss=accept done= go= kind=b n=10 snap=true");
        // A handler accepting closes the dialog at once.
        assert_eq!(lines[1], "dismiss=accept done= go= kind=a n=1 snap=false");
        assert_eq!(lines[2], "dismiss=cancel p=v");
        assert!(lines[3].starts_with("no dialog: "), "{}", lines[3]);
        let shown = shown.borrow();
        // The second showing has the handler's changes.
        assert_eq!(shown[1].values["n"], "10");
        assert_eq!(shown[1].disabled.get("go"), Some(&true));
        assert_eq!(shown[0].items["kind"].len(), 2);
        // Without a user interface: cancelled.
        let out = run(
            "var r = fl.xmlPanelFromString('<dialog><textbox id=\"t\" value=\"x\"/></dialog>'); fl.trace(r.dismiss + ' ' + r.t);",
            Box::new(Mem::default()),
        );
        assert_eq!(out.output, "cancel x\n");
        // document.xmlPanel too.
        let mut files = Mem::default();
        files.0.insert(
            "file:///e.xml".into(),
            b"<dialog><textbox id=\"t\" value=\"y\"/></dialog>".to_vec(),
        );
        let out = run(
            "var d = fl.createDocument(); fl.trace(d.xmlPanel('file:///e.xml').t);",
            Box::new(files),
        );
        assert_eq!(out.output, "y\n", "{:?}", out.error);
    }

    /// Text.getTextAttr: over the whole text, one character, or a range; undefined where the
    /// range mixes values; characterSpacing is letterSpacing.
    #[test]
    fn get_text_attr() {
        let script = "var d = fl.createDocument();\n\
             d.addNewText({left: 10, top: 10, right: 200, bottom: 40}, 'Hello world');\n\
             var t = d.selection[0];\n\
             t.setTextAttr('size', 30, 0, 5);\n\
             t.setTextAttr('fillColor', '#FF0000', 6, 11);\n\
             t = d.selection[0];\n\
             fl.trace([t.getTextAttr('size'), t.getTextAttr('size', 0, 5), t.getTextAttr('size', 2),\n\
               t.getTextAttr('size', 6), t.getTextAttr('fillColor', 6, 11), t.getTextAttr('fillColor'),\n\
               t.getTextAttr('face'), t.getTextAttr('alignment'), t.getTextAttr('characterSpacing'),\n\
               t.getTextAttr('nope', 1), t.getTextAttr('size', 50)].join('|'));\n\
             d.addNewText({left: 10, top: 60, right: 20, bottom: 70}, '');\n\
             fl.trace(d.selection[0].getTextAttr('size'));";
        let out = run(script, Box::new(Mem::default()));
        assert_eq!(out.error, None, "{}", out.output);
        assert_eq!(
            out.output,
            "|30|30|12|#ff0000||Times New Roman|left|0||12\n12\n"
        );
    }

    /// setCustomFill / setCustomStroke change the selected primitive and the toolbar; setStroke
    /// only the selection.
    #[test]
    fn stroke_setters_on_primitives() {
        let script = "var d = fl.createDocument();\n\
             d.setCustomFill({color: '#FF0000'});\n\
             d.setCustomStroke({color: '#000000', thickness: 1});\n\
             d.addNewPrimitiveRectangle({left: 50, top: 50, right: 150, bottom: 120}, 0, false, false);\n\
             d.selectAll();\n\
             d.setCustomStroke({color: '#FF00FF', thickness: 3});\n\
             d.setCustomFill({color: '#FFFF00'});\n\
             d.setStroke('#00FFFF', 7, 'solid');\n\
             var k = d.getCustomStroke('toolbar');\n\
             fl.trace(k.color + ' ' + k.thickness);";
        let out = run(script, Box::new(Mem::default()));
        assert_eq!(out.error, None, "{}", out.output);
        // The toolbar keeps setCustomStroke's stroke.
        assert_eq!(out.output.trim(), "#ff00ff 3");
        let doc = &out.documents.last().unwrap().1;
        let path = ide_command::ElementPath {
            timeline: ide_model::TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            element: vec![0],
        };
        let (fill, stroke) = ide_command::restyle::paints_of(doc, &path).unwrap();
        assert_eq!(fill.unwrap().color, "#FFFF00");
        let stroke = stroke.unwrap();
        assert_eq!(
            (stroke.paint.color.as_str(), stroke.weight),
            ("#00FFFF", 7.0)
        );
    }

    /// document.addNewText: a static field from the Text tool (legacy 5.5's own: Times New Roman 12
    /// pt in the toolbar's fill colour), growing with its text, its box at the rectangle's top left
    /// (the origin 2 px in, past the gutter), selected; right-aligned text's box ends at the
    /// rectangle's right.
    #[test]
    fn add_new_text() {
        let script = "var d = fl.createDocument();\n\
             d.setCustomFill({color: '#336699'});\n\
             d.addNewText({left: 50, top: 60, right: 250, bottom: 100}, 'Hello');\n\
             var t = d.selection[0], a = t.textRuns[0].textAttrs;\n\
             fl.trace([d.selection.length, t.elementType, t.textType, t.getTextString(),\n\
               a.face, a.size, a.fillColor, t.autoExpand, Math.round(t.x), Math.round(t.y)].join(' '));\n\
             d.addNewText({left: 10, top: 10, right: 20, bottom: 20});\n\
             fl.trace(d.getTimeline().layers[0].frames[0].elements.length + ' [' + d.selection[0].getTextString() + ']');";
        let out = run(script, Box::new(Mem::default()));
        assert_eq!(out.error, None, "{}", out.output);
        let lines: Vec<&str> = out.output.lines().collect();
        assert_eq!(
            lines[0],
            "1 text static Hello Times New Roman 12 #336699 true 52 62"
        );
        assert_eq!(lines[1], "2 []");
        // A right-aligned Text tool: the box ends at the rectangle's right edge.
        let toolbar = edit::Toolbar {
            text: Some((
                ide_command::text::Field::default(),
                ide_model::element::TextAttrs {
                    face: Some("Times New Roman".into()),
                    size: Some(12.0),
                    alignment: Some("right".into()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        let out = run_with_toolbar(
            "var d = fl.createDocument();\n\
             d.addNewText({left: 50, top: 60, right: 250, bottom: 100}, 'Hello');\n\
             var t = d.selection[0];\n\
             var right = t.left + t.width;\n\
             fl.trace(Math.round(right * 20) / 20 + ' ' + t.textRuns[0].textAttrs.alignment);",
            Box::new(Mem::default()),
            None,
            Vec::new(),
            toolbar,
        );
        assert_eq!(out.error, None, "{}", out.output);
        assert_eq!(out.output, "250 right\n");
    }

    #[test]
    fn a_symbol_inside_itself_is_refused_and_the_script_goes_on() {
        let out = run(
            r#"fl.createDocument(); var d = fl.getDocumentDOM(), lib = d.library;
               function els() { return d.getTimeline().layers[0].frames[0].elements.length; }
               d.addNewRectangle({left: 0, top: 0, right: 50, bottom: 50}, 0);
               d.selectAll(); d.convertToSymbol("movie clip", "A", "top left");
               d.selectAll(); d.convertToSymbol("movie clip", "B", "top left");
               d.selectAll(); d.clipCopy();
               lib.editItem("A");
               fl.trace(lib.addItemToDocument({x: 0, y: 0}, "B") + " " + els());
               d.clipPaste();
               fl.trace(els());"#,
            Box::new(Mem::default()),
        );
        assert_eq!(out.error, None, "{}", out.output);
        let no = "You cannot place a symbol inside itself.\n";
        assert_eq!(out.output, format!("{no}true 1\n{no}1\n"));
    }

    #[test]
    fn trace_and_files() {
        let mut m = Mem::default();
        m.0.insert("file:///a.txt".into(), b"hello".to_vec());
        let out = run(
            r#"fl.trace(FLfile.read("file:///a.txt") + " " + FLfile.exists("file:///b.txt"));
               fl.outputPanel.trace([1,2].join("-"));"#,
            Box::new(m),
        );
        assert_eq!(out.error, None);
        assert_eq!(out.output, "hello false\n1-2\n");
    }

    #[test]
    fn errors_are_reported() {
        let out = run("undefinedThing.x", Box::new(Mem::default()));
        assert!(out.error.is_some());
    }

    #[test]
    fn raw_line_separators_in_literals() {
        let out = run(
            "fl.trace(/[\u{2028}]/.test(\"a\\u2028\") + ' ' + '\u{2029}'.length);",
            Box::new(Mem::default()),
        );
        assert_eq!(out.error, None);
        assert_eq!(out.output, "true 1\n");
    }

    /// Errors caught in a loop don't exhaust the engine (see the stack limit in
    /// [`run_with_documents`]).
    #[test]
    fn many_caught_errors() {
        let out = run(
            "function f() { throw new Error('x'); }\n\
             for (var i = 0; i < 20000; i++) { try { f(); } catch (e) {} }\n\
             fl.trace('ok');",
            Box::new(Mem::default()),
        );
        assert_eq!(out.error, None);
        assert_eq!(out.output, "ok\n");
    }

    #[test]
    fn uris() {
        assert_eq!(uri_to_path("file:///Users/a%20b/c.fla"), "/Users/a b/c.fla");
        assert_eq!(drive_path("/C:/a b/c.fla".into()), "C:/a b/c.fla");
        assert_eq!(drive_path("/Users/c.fla".into()), "/Users/c.fla");
    }
}
