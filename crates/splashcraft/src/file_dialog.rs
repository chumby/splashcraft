//! The in-app file dialog (desktop): Open, Save As, Import, Export, Run Command, swatch and text
//! files. It stands in for the system dialogs legacy 5.5 uses (the web build can't show those): a
//! resizable, movable window with places, recent folders and files, a file-type menu, and name /
//! size / modified columns.
//!
//! Recent documents and folders persist in the settings folder's `recent.json`; File ▸
//! Open Recent lists the same documents.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::path::{Path, PathBuf};

use crate::{color, export_ui, icons};

/// How many recent documents and folders are kept (legacy 5.5 lists ten under Open Recent).
const RECENT_MAX: usize = 10;

/// Recently opened or saved documents, and folders files were picked from.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Recents {
    pub files: Vec<PathBuf>,
    pub dirs: Vec<PathBuf>,
    /// The documents (with files) open when SplashCraft last quit, in tab order, for
    /// Preferences ▸ General ▸ On launch ▸ Last Documents Open.
    #[serde(default)]
    pub last_open: Vec<PathBuf>,
    /// Kept in the settings folder (loaded from it); the headless app's (tests) aren't.
    #[serde(skip)]
    persist: bool,
}

fn recents_path() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("recent.json"))
}

fn push_front(list: &mut Vec<PathBuf>, p: &Path) {
    list.retain(|q| q != p);
    list.insert(0, p.to_path_buf());
    list.truncate(RECENT_MAX);
}

impl Recents {
    pub fn load() -> Self {
        Self {
            persist: true,
            ..recents_path()
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        }
    }

    fn save(&self) {
        if self.persist
            && let Some(p) = recents_path()
        {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if let Ok(json) = serde_json::to_string_pretty(self) {
                let _ = crate::write_file(p, json);
            }
        }
    }

    /// A document opened or saved (an FLA, or an XFL folder): first in Open Recent; its
    /// folder first among the recent folders.
    pub fn add_file(&mut self, p: &Path) {
        let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        push_front(&mut self.files, &p);
        if let Some(d) = p.parent() {
            push_front(&mut self.dirs, d);
        }
        self.save();
    }

    /// A folder a file was picked from or saved into.
    pub fn add_dir(&mut self, d: &Path) {
        let d = std::path::absolute(d).unwrap_or_else(|_| d.to_path_buf());
        push_front(&mut self.dirs, &d);
        self.save();
    }

    /// The documents open as SplashCraft quits.
    pub fn set_last_open(&mut self, files: Vec<PathBuf>) {
        self.last_open = files;
        self.save();
    }

    /// A document that failed to open leaves Open Recent.
    pub fn remove_file(&mut self, p: &Path) {
        let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let n = self.files.len();
        self.files.retain(|q| *q != p);
        if self.files.len() != n {
            self.save();
        }
    }

    pub fn clear_files(&mut self) {
        self.files.clear();
        self.save();
    }
}

/// One entry of the file-type menu.
#[derive(Debug, Clone)]
struct Filter {
    label: &'static str,
    /// Lower-case extensions; empty with `all` set: every file.
    exts: &'static [&'static str],
    /// XFL documents (folders holding `DOMDocument.xml`) are listed as documents.
    xfl: bool,
    all: bool,
}

/// What File ▸ Import takes (the Files panel's Import items too): images, sounds, video.
pub(crate) const IMPORT_IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "svg", "svgz",
];
/// The bitmaps among them (the Color panel's Bitmap fill imports these).
const BITMAPS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff"];
pub(crate) const IMPORT_SOUNDS: &[&str] = &["wav", "aif", "aiff", "mp3", "au", "snd"];
/// Import Video's "All Video Formats" (what legacy 5.5's Browse… enables). FLV can be embedded; the
/// others only played by the playback component.
pub(crate) const IMPORT_VIDEO: &[&str] = &[
    "flv", "f4v", "mp4", "m4v", "mov", "3gp", "3g2", "avi", "dv", "mpg", "mpeg", "wmv", "h264",
];
pub(crate) const IMPORT_SWF: &[&str] = &["swf"];
const IMPORTABLE: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "svg", "svgz", "wav", "aif", "aiff", "mp3",
    "au", "snd", "flv", "f4v", "mp4", "m4v", "mov", "3gp", "3g2", "swf", "wasm",
];
/// The file-type menu's name for WebAssembly modules.
const WASM: &str = "WebAssembly Module (*.wasm)";

const fn f(label: &'static str, exts: &'static [&'static str]) -> Filter {
    Filter {
        label,
        exts,
        xfl: false,
        all: false,
    }
}

const ALL: Filter = Filter {
    label: "All Files (*.*)",
    exts: &[],
    xfl: false,
    all: true,
};

impl Filter {
    fn accepts(&self, e: &Entry) -> bool {
        if e.dir {
            return e.xfl && self.xfl;
        }
        self.all || e.ext.as_deref().is_some_and(|x| self.exts.contains(&x))
    }
}

/// A folder's entry, read once per visit (or Refresh).
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    path: PathBuf,
    name: String,
    /// Lower-case extension.
    ext: Option<String>,
    dir: bool,
    /// An XFL document folder.
    xfl: bool,
    size: u64,
    modified: Option<std::time::SystemTime>,
}

fn read_entries(dir: &Path) -> Result<Vec<Entry>, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut v: Vec<Entry> = rd
        .flatten()
        .filter_map(|de| {
            let name = de.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            let path = de.path();
            // Follows symlinks, as a folder link should open as a folder.
            let md = std::fs::metadata(&path).ok();
            let dir = md.as_ref().is_some_and(std::fs::Metadata::is_dir);
            Some(Entry {
                xfl: dir && path.join("DOMDocument.xml").is_file(),
                ext: (!dir)
                    .then(|| path.extension().map(|e| e.to_string_lossy().to_lowercase()))
                    .flatten(),
                size: md.as_ref().map_or(0, std::fs::Metadata::len),
                modified: md.and_then(|m| m.modified().ok()),
                path,
                name,
                dir,
            })
        })
        .collect();
    v.sort_by_key(|e| (!(e.dir && !e.xfl), e.name.to_lowercase()));
    Ok(v)
}

/// The column the list is sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortBy {
    Name,
    Size,
    Modified,
}

/// The folder an uncompressed document saved as `path` is written to: `…/name.xfl` chosen
/// (the folder `name` beside it), the marker inside its folder (a folder opened or saved
/// before), or a folder. `None` for an FLA.
pub fn xfl_folder(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        return Some(path.to_path_buf());
    }
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xfl"))
    {
        return None;
    }
    match path.parent() {
        Some(d)
            if d.file_name() == path.file_stem()
                || (path.is_file() && d.join("DOMDocument.xml").is_file()) =>
        {
            Some(d.to_path_buf())
        }
        _ => Some(path.with_extension("")),
    }
}

/// The dialog's purpose and its state.
#[derive(Debug)]
pub struct OpenDialog {
    pub dir: PathBuf,
    pub error: Option<String>,
    /// Save As: the file name to save under (`None`: opening).
    pub save: Option<String>,
    /// Importing an image (`Some(true)`: onto the stage) rather than opening.
    pub import: Option<bool>,
    /// With `import`: the Import Video wizard's Browse…, with legacy 5.5's video filters.
    pub video: bool,
    /// Commands ▸ Run Command: picking a JSFL script to run.
    pub script: bool,
    /// Swatches panel ▸ Add Colors, Replace Colors or Save Colors: a swatch file.
    pub swatches: Option<color::SwatchMenu>,
    /// Output panel ▸ Save to File: a text file.
    pub text: bool,
    /// File ▸ Import ▸ Open External Library: an FLA whose library to show.
    pub external: bool,
    /// File ▸ Export ▸ Export Image or Movie: the kind and the Format menu's choice.
    pub export: Option<(export_ui::Kind, usize)>,
    /// A script's `fl.browseForFileURL` / `browseForFolderURL`: any file, the script's title;
    /// saving adds no extension; a folder is chosen with Choose (the selected one, else the one
    /// shown).
    pub browse: Option<ide_jsfl::files::Browse>,
    /// Motion Presets ▸ Import… (into a custom folder) or Export… (this preset file).
    pub preset: Option<PresetFile>,
    /// Actions panel ▸ Import Script… (`false`) or Export Script… (`true`, the text in the
    /// app's `save_text`): an ActionScript file.
    pub as_file: Option<bool>,
    /// The Library's Edit with…, Edit Class and Export SWF….
    pub library: Option<LibraryFile>,
    /// The Strings panel's Import XML…: an XLIFF file.
    pub strings_xml: bool,
    /// Code Snippets ▸ Import Code Snippets XML (`false`) or Export Code Snippets XML (`true`): an
    /// .xml file, in dialogs titled as legacy 5.5's.
    pub snippets_xml: Option<bool>,
    /// With `import`: the Color panel's Bitmap fill, a bitmap only ("All Image Formats").
    pub bitmap: bool,
    /// With `import`: File ▸ Import ▸ Import WebAssembly…'s module.
    pub wasm: bool,
    /// Publish Settings ▸ Import profile… (`false`) or Export profile… (`true`, the file in the
    /// app's `save_text`): a profile file, "Profile (*.xml)".
    pub profile: Option<bool>,
    /// Properties ▸ CUE POINTS ▸ Import ActionScript Cue Points (`false`) or Export Cue Points
    /// (`true`, the text in the app's `save_text`): "Cue Point Files (*.xml)".
    pub cue_points: Option<bool>,
    /// Commands ▸ Import Motion XML (`false`) or Export Motion XML (`true`, the text in the app's
    /// `save_text`), titled as legacy 5.5's.
    pub motion_xml: Option<bool>,
    /// Component Inspector ▸ Import XML Schema on the selected instance's top-level field (its
    /// index): a sample XML file, "XML Files", in a dialog titled "Open" as legacy 5.5's.
    pub xml_schema: Option<usize>,
    /// Properties ▸ a video component's Content Path dialog: its folder button, a video.
    pub content_path: bool,
    /// An FLVPlayback's Export Frame: this PNG, saved under the name typed as it is ("Export
    /// Image").
    pub frame_png: Option<Vec<u8>>,
    /// Component Definition's Browse… (a SWF) or the icon menu's Custom… (a PNG).
    pub component: Option<crate::library_tools::CompPick>,
    /// The ActionScript settings' Browse buttons: a SWC, a folder or a preloader SWF.
    pub as_path: Option<crate::publish_settings::PathPick>,
    /// A movie's `FileReference` dialog in Test Movie: the files its filters allow, with no type
    /// menu, titled as legacy 5.5's.
    pub movie: Option<ide_player::FileRequest>,
    /// With `movie` asking for several files: the names added with Ctrl or Shift.
    pub(crate) many: Vec<String>,
    /// The file-type menu's choice.
    pub(crate) filter: usize,
    /// The name field when opening (the selected file, or a typed name or path).
    pub(crate) name: String,
    /// Back / Forward: the folders visited, and where in them we are.
    pub(crate) history: Vec<PathBuf>,
    pub(crate) at: usize,
    /// The listed folder's entries (`dir` as read).
    pub(crate) listing: Option<(PathBuf, Result<Vec<Entry>, String>)>,
    /// The path field as typed (applied on Enter).
    pub(crate) path_text: Option<String>,
    pub(crate) sort: (SortBy, bool),
    /// Save As over an existing file: asking to replace it.
    pub(crate) replace: Option<PathBuf>,
    /// The footer's Cancel was pressed.
    pub(crate) cancelled: bool,
    /// Choosing a folder ▸ New Folder: the name being typed for it.
    pub(crate) new_folder: Option<String>,
}

/// Motion Presets' file: imported into a Custom Presets folder ("" its root), or this
/// preset exported.
#[derive(Debug, Clone, PartialEq)]
pub enum PresetFile {
    Import(String),
    Export(PathBuf),
}

/// The Library's file choices: an application for Edit with… (that item), where Edit Class
/// saves a new class file (this text), where Export SWF… writes a symbol's SWF.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryFile {
    EditWith(String),
    NewClass(String),
    ExportSwf(String),
    /// Export SWC File…: this symbol's SWC.
    ExportSwc(String),
    /// Bitmap Properties ▸ Import…: a picture to put in this bitmap's place.
    ReplaceBitmap(String),
    /// Video Properties ▸ Import…: an FLV to embed in this video's place.
    ReplaceVideo(String),
    /// Video Properties ▸ Export…: this video as an FLV.
    ExportFlv(String),
    /// Symbol Properties ▸ Source File…: the document to share a symbol from.
    SharingSource,
}

/// What the dialog did this frame.
pub enum Outcome {
    Open,
    Cancel,
    Chosen(PathBuf),
}

impl OpenDialog {
    /// Opening a document from `dir`; set the other fields for the other purposes.
    pub fn at(dir: PathBuf) -> Self {
        Self {
            history: vec![dir.clone()],
            dir,
            error: None,
            save: None,
            import: None,
            video: false,
            script: false,
            swatches: None,
            preset: None,
            as_file: None,
            library: None,
            strings_xml: false,
            snippets_xml: None,
            bitmap: false,
            wasm: false,
            profile: None,
            cue_points: None,
            motion_xml: None,
            xml_schema: None,
            frame_png: None,
            content_path: false,
            component: None,
            as_path: None,
            movie: None,
            many: Vec::new(),
            text: false,
            external: false,
            export: None,
            browse: None,
            filter: 0,
            name: String::new(),
            at: 0,
            listing: None,
            path_text: None,
            sort: (SortBy::Name, true),
            replace: None,
            cancelled: false,
            new_folder: None,
        }
    }

    pub fn title(&self) -> String {
        use ide_jsfl::files::BrowseKind;
        if let Some(m) = &self.movie {
            return m.title().into();
        }
        if let Some(b) = &self.browse {
            return match b.kind {
                // Legacy 5.5 shows the description inside the dialog.
                BrowseKind::Folder => "Choose a Folder".into(),
                // fl.saveDocumentAs: File ▸ Save As, titled "Save" in legacy 5.5.
                BrowseKind::SaveDocument => "Save".into(),
                BrowseKind::ExportMovie => "Export Movie".into(),
                _ if !b.title.is_empty() => b.title.clone(),
                BrowseKind::Save => "Save".into(),
                BrowseKind::Open => "Open".into(),
            };
        }
        match (self.save.is_some(), self.import) {
            _ if self.export.is_some_and(|e| e.0 == export_ui::Kind::Image) => "Export Image",
            _ if self.export.is_some() => "Export Movie",
            _ if self.script => "Run Command",
            _ if matches!(self.preset, Some(PresetFile::Import(_))) => "Import Motion Preset",
            _ if self.preset.is_some() => "Export Motion Preset",
            _ if matches!(self.library, Some(LibraryFile::EditWith(_))) => "Select External Editor",
            _ if matches!(self.library, Some(LibraryFile::NewClass(_))) => "Save As",
            _ if matches!(self.library, Some(LibraryFile::ExportSwf(_))) => "Export SWF",
            _ if matches!(self.library, Some(LibraryFile::ExportSwc(_))) => "Export SWC File",
            _ if matches!(self.library, Some(LibraryFile::ReplaceBitmap(_))) => "Import Bitmap",
            _ if matches!(self.library, Some(LibraryFile::ReplaceVideo(_))) => "Import Video",
            _ if matches!(self.library, Some(LibraryFile::ExportFlv(_))) => "Export FLV",
            // Legacy 5.5's IDS_BROWSE_FOR_FLASHSOURCE.
            _ if matches!(self.library, Some(LibraryFile::SharingSource)) => {
                "Browse for source file"
            }
            _ if self.as_file == Some(false) => "Import Script",
            _ if self.as_file.is_some() => "Export Script",
            _ if self.text => "Save Output",
            _ if self.strings_xml => "Select an XML file to be opened:",
            _ if self.snippets_xml == Some(false) => "Select a code snippets xml file to import.",
            _ if self.snippets_xml.is_some() => "Save code snippets as an xml.",
            _ if self.as_path.is_some() => self.as_path.map_or("", |p| p.title()),
            _ if self.cue_points == Some(false) => "Import ActionScript Cue Points",
            _ if self.content_path => "Content Path",
            _ if self.frame_png.is_some() => "Export Image",
            _ if self.cue_points.is_some() => "Export Cue Points File",
            _ if self.motion_xml == Some(false) => "Open Motion XML",
            _ if self.motion_xml.is_some() => "Save Motion XML as…",
            _ if self.profile == Some(false) => "Import Profile",
            _ if self.profile.is_some() => "Export Profile",
            _ if self.external => "Open as Library",
            _ if self.swatches.is_some() => match self.swatches {
                Some(color::SwatchMenu::Add) => "Add Colors",
                Some(color::SwatchMenu::Replace) => "Replace Colors",
                _ => "Save Colors",
            },
            (true, _) => "Save As",
            _ if self.import.is_some() && self.wasm => "Import WebAssembly",
            (_, Some(true)) => "Import to Stage",
            (_, Some(false)) => "Import to Library",
            _ => "Open",
        }
        .into()
    }

    /// A script's `fl.saveDocumentAs`: saving a document, as File ▸ Save As.
    fn saving_document(&self) -> bool {
        self.browse
            .as_ref()
            .is_some_and(|b| b.kind == ide_jsfl::files::BrowseKind::SaveDocument)
    }

    /// Choosing a folder for a script.
    fn folder(&self) -> bool {
        self.browse
            .as_ref()
            .is_some_and(|b| b.kind == ide_jsfl::files::BrowseKind::Folder)
            || self.as_path.is_some_and(|p| p.folder())
    }

    /// Opening a document (File ▸ Open or Open External Library): recent documents are
    /// offered.
    fn documents(&self) -> bool {
        self.save.is_none()
            && self.import.is_none()
            && self.browse.is_none()
            && !self.script
            && self.swatches.is_none()
            && self.preset.is_none()
            && self.as_file.is_none()
            && self.library.is_none()
            && self.profile.is_none()
            && self.cue_points.is_none()
            && self.motion_xml.is_none()
            && self.xml_schema.is_none()
            && !self.content_path
            && self.frame_png.is_none()
            && self.component.is_none()
            && self.as_path.is_none()
            && !self.strings_xml
            && self.snippets_xml.is_none()
            && !self.text
    }

    fn filters(&self) -> Vec<Filter> {
        // A movie's dialog: its own filters decide ([`ide_player::FileRequest::accepts`]).
        if self.movie.is_some() {
            return vec![ALL];
        }
        if let Some((k, i)) = self.export {
            // The Format menu chooses the type.
            let _ = (k, i);
            return vec![ALL];
        }
        if self.text {
            return vec![f("Text Files (*.txt)", &["txt"]), ALL];
        }
        // Export Frame: legacy 5.5's dialog has no type menu; any name.
        if self.frame_png.is_some() {
            return vec![ALL];
        }
        if self.strings_xml {
            // Legacy 5.5's IDS_STRINGS_IMPORT_FORMAT.
            return vec![f("XML Files", &["xml", "xlf"]), ALL];
        }
        if self.snippets_xml.is_some() {
            // Legacy 5.5's "Enable: XML".
            return vec![f("XML", &["xml"])];
        }
        if self.profile.is_some() {
            return vec![f("Profile (*.xml)", &["xml"])];
        }
        if self.cue_points.is_some() {
            return vec![f("Cue Point Files (*.xml)", &["xml"])];
        }
        if self.xml_schema.is_some() || self.motion_xml.is_some() {
            return vec![f("XML Files", &["xml"])];
        }
        if self.content_path {
            return vec![f("All Video Formats", IMPORT_VIDEO), ALL];
        }
        if let Some(p) = self.component {
            let (label, exts) = p.filter();
            return vec![f(label, exts)];
        }
        if let Some(p) = self.as_path {
            return match p {
                // Legacy 5.5's filter (named as the Project panel names the files).
                crate::publish_settings::PathPick::Swc(_) => {
                    vec![f("SWC Component (*.swc)", &["swc"])]
                }
                crate::publish_settings::PathPick::PreloaderSwf => {
                    vec![f("SWF Movie (*.swf)", &["swf"]), ALL]
                }
                _ => vec![ALL],
            };
        }
        if self.preset.is_some() {
            return vec![f("Motion Presets (*.xml)", &["xml"]), ALL];
        }
        if self.as_file.is_some() || matches!(self.library, Some(LibraryFile::NewClass(_))) {
            return vec![f("ActionScript Files (*.as)", &["as"]), ALL];
        }
        if matches!(self.library, Some(LibraryFile::ExportSwf(_))) {
            return vec![f("SWF Movie (*.swf)", &["swf"]), ALL];
        }
        if matches!(self.library, Some(LibraryFile::ExportSwc(_))) {
            return vec![f("SWC Files (*.swc)", &["swc"]), ALL];
        }
        if matches!(
            self.library,
            Some(LibraryFile::ReplaceVideo(_) | LibraryFile::ExportFlv(_))
        ) {
            return vec![f("FLV Video (*.flv)", &["flv"]), ALL];
        }
        if matches!(self.library, Some(LibraryFile::SharingSource)) {
            return vec![
                f("SplashCraft Document (*.fla, *.xfl)", &["fla", "xfl"]),
                ALL,
            ];
        }
        if matches!(self.library, Some(LibraryFile::ReplaceBitmap(_))) {
            return vec![
                f(
                    "Images (*.png, *.jpg, *.gif, *.bmp, *.tif)",
                    &["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff"],
                ),
                ALL,
            ];
        }
        if self.library.is_some() {
            return vec![ALL];
        }
        if self.browse.is_some() && !self.saving_document() {
            return vec![ALL];
        }
        if self.import.is_some() && self.video {
            // Import Video ▸ Browse…'s Enable menu, as legacy 5.5 has it.
            return vec![
                f("All Video Formats", IMPORT_VIDEO),
                f("FLV and F4V Video (*.flv, *.f4v)", &["flv", "f4v"]),
                f("MPEG-4 Files (*.mp4, *.m4v)", &["mp4", "m4v"]),
                f("QuickTime Movie (*.mov)", &["mov"]),
                f(
                    "3GPP/3GPP2 for Mobile Devices (*.3gp, *.3g2)",
                    &["3gp", "3g2"],
                ),
                ALL,
            ];
        }
        if self.import.is_some() && self.wasm {
            return vec![f(WASM, &["wasm"]), ALL];
        }
        if self.import.is_some() && self.bitmap {
            return vec![
                f("All Image Formats", BITMAPS),
                f("PNG Image (*.png)", &["png"]),
                f("JPEG Image (*.jpg, *.jpeg)", &["jpg", "jpeg"]),
                f("GIF Image (*.gif)", &["gif"]),
                f("Windows Bitmap (*.bmp)", &["bmp"]),
                f("TIFF Image (*.tif, *.tiff)", &["tif", "tiff"]),
            ];
        }
        if self.import.is_some() {
            return vec![
                f("All Importable Files", IMPORTABLE),
                f(
                    "Images (*.png, *.jpg, *.gif, *.bmp, *.tif, *.svg)",
                    IMPORT_IMAGES,
                ),
                f("PNG Image (*.png)", &["png"]),
                f("JPEG Image (*.jpg, *.jpeg)", &["jpg", "jpeg"]),
                f("GIF Image (*.gif)", &["gif"]),
                f("Windows Bitmap (*.bmp)", &["bmp"]),
                f("TIFF Image (*.tif, *.tiff)", &["tif", "tiff"]),
                f("SVG Image (*.svg, *.svgz)", &["svg", "svgz"]),
                f("Sounds (*.wav, *.aif, *.mp3, *.au)", IMPORT_SOUNDS),
                f(
                    "Video (*.flv, *.f4v, *.mp4, *.m4v, *.mov, *.3gp)",
                    IMPORT_VIDEO,
                ),
                f("SWF Movie (*.swf)", IMPORT_SWF),
                f(WASM, &["wasm"]),
                ALL,
            ];
        }
        if let Some(op) = self.swatches {
            if op == color::SwatchMenu::Save {
                return vec![
                    f("Swatch Files (*.clr, *.act)", &["clr", "act"]),
                    f("Color Set (*.clr)", &["clr"]),
                    f("Color Table (*.act)", &["act"]),
                ];
            }
            return vec![
                f(
                    "All Swatch Files (*.clr, *.act, *.gif)",
                    &["clr", "act", "gif"],
                ),
                f("Color Set (*.clr)", &["clr"]),
                f("Color Table (*.act)", &["act"]),
                f("GIF Image (*.gif)", &["gif"]),
            ];
        }
        if self.script {
            return vec![f("JSFL Script (*.jsfl)", &["jsfl"]), ALL];
        }
        let xfl = |label, exts| Filter {
            xfl: true,
            ..f(label, exts)
        };
        if self.save.is_some() {
            // Legacy 5.5's Save As types: an uncompressed document is a folder of that name holding
            // `<name>.xfl`.
            return vec![
                f("FLA Document (*.fla)", &["fla"]),
                f("Uncompressed FLA Document (*.xfl)", &["xfl"]),
            ];
        }
        if self.external {
            return vec![xfl("FLA Documents (*.fla, *.xfl)", &["fla"]), ALL];
        }
        // Legacy 5.5's Enable list, its JSFL entry named without the vendor's name. A SWF plays in
        // Test Movie's window, as legacy 5.5 opens one in SWF Player; a script opens in the script
        // editor.
        vec![
            xfl(
                "All Formats (*.fla, *.xfl, *.swf, *.as, *.asc, *.jsfl, *.avm1, *.avm2)",
                &["fla", "swf", "as", "asc", "jsfl", "avm1", "avm2"],
            ),
            f(
                "All Script Formats (*.as, *.asc, *.jsfl, *.avm1, *.avm2)",
                &["as", "asc", "jsfl", "avm1", "avm2"],
            ),
            f("ActionScript File (*.as)", &["as"]),
            xfl("XFL Document (XFL folder)", &[]),
            f("Communications File (*.asc)", &["asc"]),
            f("FLA Document (*.fla)", &["fla"]),
            f("JSFL File (*.jsfl)", &["jsfl"]),
            f("SWF Movie (*.swf)", &["swf"]),
            f("Bytecode Assembly (*.avm1, *.avm2)", &["avm1", "avm2"]),
            ALL,
        ]
    }

    /// Goes to `d`, recording it for Back.
    fn go(&mut self, d: PathBuf) {
        if d == self.dir {
            return;
        }
        self.history.truncate(self.at + 1);
        self.history.push(d.clone());
        self.at = self.history.len() - 1;
        self.dir = d;
        self.path_text = None;
        self.error = None;
        if self.save.is_none() {
            self.name.clear();
        }
    }

    /// The file named in the name field (or the save name), as a full path.
    fn named(&self) -> Option<PathBuf> {
        let n = match &self.save {
            Some(s) => s.trim(),
            None => self.name.trim(),
        };
        if n.is_empty() {
            return None;
        }
        let p = Path::new(n);
        Some(if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.dir.join(p)
        })
    }

    /// Save As: the name with the type's extension added unless one is typed.
    fn save_path(&self) -> Option<PathBuf> {
        let mut p = self.named()?;
        let n = p.file_name()?.to_string_lossy().into_owned();
        let with = if let Some((k, f)) = self.export {
            let e = export_ui::formats(k)[f].1;
            (!n.to_ascii_lowercase().ends_with(&format!(".{e}"))).then(|| format!("{n}.{e}"))
        } else if let Some(b) = &self.browse
            && b.kind == ide_jsfl::files::BrowseKind::ExportMovie
        {
            // The extension of the name it started with.
            let e = b.title.rsplit('.').next().unwrap_or("swf");
            (!n.to_ascii_lowercase().ends_with(&format!(".{e}"))).then(|| format!("{n}.{e}"))
        } else if self.text
            || self.frame_png.is_some()
            || (self.browse.is_some() && !self.saving_document())
        {
            None
        } else if self.preset.is_some()
            || self.profile.is_some()
            || self.cue_points.is_some()
            || self.motion_xml.is_some()
            || self.snippets_xml.is_some()
        {
            (!n.to_ascii_lowercase().ends_with(".xml")).then(|| format!("{n}.xml"))
        } else if self.as_file.is_some() || matches!(self.library, Some(LibraryFile::NewClass(_))) {
            (!n.to_ascii_lowercase().ends_with(".as")).then(|| format!("{n}.as"))
        } else if matches!(self.library, Some(LibraryFile::ExportSwf(_))) {
            (!n.to_ascii_lowercase().ends_with(".swf")).then(|| format!("{n}.swf"))
        } else if matches!(self.library, Some(LibraryFile::ExportSwc(_))) {
            (!n.to_ascii_lowercase().ends_with(".swc")).then(|| format!("{n}.swc"))
        } else if matches!(self.library, Some(LibraryFile::ExportFlv(_))) {
            (!n.to_ascii_lowercase().ends_with(".flv")).then(|| format!("{n}.flv"))
        } else if self.swatches.is_some() {
            // A Color Set (.clr) unless a Color Table (.act) is named.
            ide_command::swatch_file::Format::of(&n)
                .is_none()
                .then(|| format!("{n}.clr"))
        } else if self.filter == 1 || n.to_ascii_lowercase().ends_with(".xfl") {
            // Uncompressed: `name.xfl` (the folder `name` is made when saving).
            let stem = n.strip_suffix(".fla").unwrap_or(&n);
            (!stem.to_ascii_lowercase().ends_with(".xfl")).then(|| format!("{stem}.xfl"))
        } else {
            (!n.to_ascii_lowercase().ends_with(".fla")).then(|| format!("{n}.fla"))
        };
        if let Some(w) = with {
            p.set_file_name(w);
        }
        Some(p)
    }

    /// New Folder: makes folder `name` in the one shown and selects it.
    fn make_folder(&mut self, name: &str) -> Result<(), String> {
        let n = name.trim();
        if n.is_empty() || n.contains(['/', '\\']) || n == "." || n == ".." {
            return Err(format!("“{n}” can't be used as a folder's name."));
        }
        let p = self.dir.join(n);
        if p.exists() {
            return Err(format!(
                "The name “{n}” is already taken. Please choose a different name."
            ));
        }
        std::fs::create_dir(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        self.listing = None;
        self.name = n.to_owned();
        self.error = None;
        Ok(())
    }

    /// Open / Save: the chosen file, or a folder to enter, or nothing yet.
    fn confirm(&mut self) -> Option<PathBuf> {
        if self.folder() {
            // The folder selected in the list, else the one shown.
            return Some(
                self.named()
                    .filter(|p| p.is_dir())
                    .unwrap_or_else(|| self.dir.clone()),
            );
        }
        let p = self.named()?;
        if p.is_dir() && !(p.join("DOMDocument.xml").is_file() && self.documents()) {
            self.go(p);
            if let Some(s) = &mut self.save {
                s.clear();
            }
            return None;
        }
        if self.save.is_some() {
            let p = self.save_path()?;
            // An uncompressed document's folder in use is asked about too.
            let taken = p.exists()
                || (p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xfl"))
                    && xfl_folder(&p)
                        .and_then(|d| std::fs::read_dir(d).ok())
                        .is_some_and(|mut d| d.next().is_some()));
            if taken && self.replace.as_ref() != Some(&p) {
                self.replace = Some(p);
                return None;
            }
            return Some(p);
        }
        if p.exists() {
            Some(p)
        } else {
            self.error = Some(format!("{} doesn't exist.", p.display()));
            None
        }
    }

    /// The files a movie's dialog chose, `first` the one confirmed: with several asked for,
    /// every one selected (in the order picked), else `first` alone.
    pub fn chosen_files(&self, first: PathBuf) -> Vec<PathBuf> {
        if self.many.len() > 1 {
            self.many.iter().map(|n| self.dir.join(n)).collect()
        } else {
            vec![first]
        }
    }

    /// Draws the dialog; `doc_dir` is the open document's folder (a place).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        recents: &mut Recents,
        doc_dir: Option<&Path>,
    ) -> Outcome {
        let mut open = true;
        let mut out = None;
        let filters = self.filters();
        self.filter = self.filter.min(filters.len() - 1);
        if self.listing.as_ref().is_none_or(|(d, _)| *d != self.dir) {
            self.listing = Some((self.dir.clone(), read_entries(&self.dir)));
        }
        egui::Window::new(self.title())
            .id(egui::Id::new("file dialog"))
            .open(&mut open)
            .default_size([760.0, 460.0])
            .min_size([480.0, 280.0])
            .resizable(true)
            .collapsible(false)
            .show_modal(ctx, |ui| {
                self.toolbar(ui);
                egui::Panel::bottom("file dialog footer")
                    .resizable(false)
                    .show(ui, |ui| {
                        if let Some(p) = self.footer(ui, &filters) {
                            out = Some(p);
                        }
                    });
                egui::Panel::left("file dialog places")
                    .resizable(true)
                    .default_size(170.0)
                    .min_size(110.0)
                    .show(ui, |ui| {
                        if let Some(p) = self.places(ui, recents, doc_dir) {
                            out = Some(p);
                        }
                    });
                egui::CentralPanel::no_frame().show(ui, |ui| {
                    if let Some(p) = self.list(ui, &filters[self.filter]) {
                        out = Some(p);
                    }
                });
            });
        if let Some(p) = out {
            if let Some(d) = p.parent() {
                recents.add_dir(d);
            }
            return Outcome::Chosen(p);
        }
        if open && !self.cancelled {
            Outcome::Open
        } else {
            Outcome::Cancel
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.at > 0, egui::Button::new("◀"))
                .on_hover_text("Back")
                .clicked()
            {
                self.at -= 1;
                self.dir = self.history[self.at].clone();
                self.path_text = None;
            }
            if ui
                .add_enabled(self.at + 1 < self.history.len(), egui::Button::new("▶"))
                .on_hover_text("Forward")
                .clicked()
            {
                self.at += 1;
                self.dir = self.history[self.at].clone();
                self.path_text = None;
            }
            let up = self.dir.parent().map(Path::to_path_buf);
            if icons::small_button(ui, icons::Icon::FolderUp, false, up.is_some())
                .on_hover_text("Enclosing folder")
                .clicked()
                && let Some(p) = up
            {
                self.go(p);
            }
            if ui.button("⟳").on_hover_text("Refresh").clicked() {
                self.listing = None;
            }
            let mut text = self
                .path_text
                .clone()
                .unwrap_or_else(|| self.dir.display().to_string());
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY));
            if r.changed() {
                self.path_text = Some(text.clone());
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                crate::modal::take_keys(ui.ctx());
                let p = PathBuf::from(text.trim());
                if p.is_dir() {
                    self.go(p);
                } else {
                    self.error = Some(format!("{} isn't a folder.", p.display()));
                }
            } else if r.lost_focus() {
                self.path_text = None;
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.add_space(2.0);
    }

    /// The side bar: places, recent folders, recent documents. Returns a recent document
    /// double-clicked.
    fn places(
        &mut self,
        ui: &mut egui::Ui,
        recents: &mut Recents,
        doc_dir: Option<&Path>,
    ) -> Option<PathBuf> {
        let mut out = None;
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        let mut places: Vec<(String, PathBuf)> = Vec::new();
        if let Some(h) = &home {
            places.push(("Home".into(), h.clone()));
            for n in ["Desktop", "Documents", "Downloads"] {
                if h.join(n).is_dir() {
                    places.push((n.into(), h.join(n)));
                }
            }
        }
        if let Some(d) = doc_dir {
            places.push(("Document's folder".into(), d.to_path_buf()));
        }
        if let Ok(d) = std::env::current_dir() {
            places.push(("Working folder".into(), d));
        }
        #[cfg(windows)]
        places.extend((drives().into_iter()).map(|d| (d.display().to_string(), d)));
        let place = |ui: &mut egui::Ui, label: &str, p: &Path, here: bool| {
            ui.add(
                egui::Button::selectable(here, label)
                    .truncate()
                    .min_size(egui::vec2(ui.available_width(), 0.0)),
            )
            .on_hover_text(p.display().to_string())
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.strong("Places");
                for (label, p) in &places {
                    if place(ui, label, p, *p == self.dir).clicked() {
                        self.go(p.clone());
                    }
                }
                let dirs: Vec<PathBuf> = recents
                    .dirs
                    .iter()
                    .filter(|d| d.is_dir())
                    .cloned()
                    .collect();
                if !dirs.is_empty() {
                    ui.add_space(6.0);
                    ui.strong("Recent Folders");
                    for d in dirs {
                        let label = d.file_name().map_or_else(
                            || d.display().to_string(),
                            |n| n.to_string_lossy().into_owned(),
                        );
                        if place(ui, &label, &d, d == self.dir).clicked() {
                            self.go(d);
                        }
                    }
                }
                if self.documents() {
                    let files: Vec<PathBuf> = recents
                        .files
                        .iter()
                        .filter(|p| p.exists())
                        .cloned()
                        .collect();
                    if !files.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.strong("Recent Files");
                            if ui
                                .small_button("Clear")
                                .on_hover_text("Clear the list")
                                .clicked()
                            {
                                recents.clear_files();
                            }
                        });
                        for p in files {
                            let label = p
                                .file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                            let r = place(ui, &label, &p, false);
                            if r.double_clicked() {
                                out = Some(p.clone());
                            } else if r.clicked() {
                                if let Some(d) = p.parent() {
                                    self.go(d.to_path_buf());
                                }
                                self.name = label;
                            }
                        }
                    }
                }
            });
        out
    }

    /// The folder's contents. Returns a file double-clicked (opening).
    fn list(&mut self, ui: &mut egui::Ui, filter: &Filter) -> Option<PathBuf> {
        let mut out = None;
        let entries: Vec<Entry> = match self.listing.as_ref().map(|(_, l)| l) {
            Some(Ok(v)) => v
                .iter()
                .filter(|e| {
                    (e.dir && !(e.xfl && filter.xfl))
                        || (filter.accepts(e)
                            && self.movie.as_ref().is_none_or(|m| m.accepts(&e.name)))
                })
                .cloned()
                .collect(),
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
                return None;
            }
            None => Vec::new(),
        };
        let mut entries = entries;
        let (by, up) = self.sort;
        entries.sort_by(|a, b| {
            let folder = |e: &Entry| !(e.dir && !e.xfl);
            let o = match by {
                SortBy::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortBy::Size => a.size.cmp(&b.size),
                SortBy::Modified => a.modified.cmp(&b.modified),
            };
            folder(a)
                .cmp(&folder(b))
                .then(if up { o } else { o.reverse() })
        });
        let selected = match &self.save {
            Some(s) => s.clone(),
            None => self.name.clone(),
        };
        // Choosing a folder: files are shown greyed, as in legacy 5.5.
        let choosing = self.folder();
        let row_h = ui.text_style_height(&egui::TextStyle::Body).max(16.0) + 4.0;
        let w = ui.available_width();
        let size_w = 80.0;
        let date_w = 140.0;
        let name_w = (w - size_w - date_w - 16.0).max(120.0);
        // Column headers: click to sort, again to reverse.
        ui.horizontal(|ui| {
            for (col, label, width) in [
                (SortBy::Name, "Name", name_w),
                (SortBy::Size, "Size", size_w),
                (SortBy::Modified, "Modified", date_w),
            ] {
                let arrow = if by == col {
                    if up { " ⏶" } else { " ⏷" }
                } else {
                    ""
                };
                if ui
                    .add_sized(
                        [width, row_h],
                        egui::Button::new(egui::RichText::new(format!("{label}{arrow}")).strong())
                            .frame(false),
                    )
                    .clicked()
                {
                    self.sort = if by == col { (col, !up) } else { (col, true) };
                }
            }
        });
        ui.separator();
        let mut go_to = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, row_h, entries.len(), |ui, rows| {
                for e in &entries[rows] {
                    let folder = e.dir && !e.xfl;
                    let resp = ui
                        .horizontal(|ui| {
                            ui.set_min_height(row_h);
                            let (icon, tip) = if folder {
                                (icons::Icon::LibFolder, "Folder")
                            } else {
                                (icons::Icon::Document, "File")
                            };
                            icons::glyph(ui, icon, tip);
                            let r = ui.add_enabled(
                                folder || !choosing,
                                egui::Button::selectable(
                                    selected == e.name || self.many.contains(&e.name),
                                    e.name.as_str(),
                                )
                                // A trailing grow atom: the name left-aligned.
                                .right_text("")
                                .truncate()
                                .min_size(egui::vec2(name_w - 22.0, row_h)),
                            );
                            let size = if e.dir {
                                String::new()
                            } else {
                                human_size(e.size)
                            };
                            ui.add_sized([size_w, row_h], egui::Label::new(size));
                            ui.add_sized(
                                [date_w, row_h],
                                egui::Label::new(e.modified.map(date).unwrap_or_default()),
                            );
                            r
                        })
                        .inner;
                    if resp.double_clicked() {
                        if folder {
                            go_to = Some(e.path.clone());
                        } else if self.save.is_some() {
                            if let Some(s) = &mut self.save {
                                *s = e.name.clone();
                            }
                            out = self.confirm();
                        } else {
                            out = Some(e.path.clone());
                        }
                    } else if resp.clicked() && (!folder || choosing) {
                        // Several files: Ctrl or Shift adds (or takes away) one.
                        let add = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                        if !folder
                            && add
                            && matches!(
                                self.movie,
                                Some(ide_player::FileRequest::Open { multiple: true, .. })
                            )
                        {
                            if self.many.is_empty() && !self.name.is_empty() {
                                self.many.push(self.name.clone());
                            }
                            match self.many.iter().position(|n| *n == e.name) {
                                Some(i) => {
                                    self.many.remove(i);
                                }
                                None => self.many.push(e.name.clone()),
                            }
                            self.name = self.many.last().cloned().unwrap_or_default();
                            continue;
                        }
                        self.many.clear();
                        match &mut self.save {
                            Some(s) => *s = e.name.clone(),
                            None => self.name = e.name.clone(),
                        }
                        self.replace = None;
                    }
                }
            });
        if let Some(d) = go_to {
            self.go(d);
        }
        out
    }

    /// The name field, the file-type menu (or Export's Format menu), and the buttons.
    fn footer(&mut self, ui: &mut egui::Ui, filters: &[Filter]) -> Option<PathBuf> {
        let mut out = None;
        let mut cancel = false;
        ui.add_space(4.0);
        let saving = self.save.is_some();
        let choosing = self.folder();
        let label_w = 70.0;
        if choosing {
            // The script's description, where legacy 5.5 shows it.
            let d = self
                .browse
                .as_ref()
                .map(|b| b.title.clone())
                .unwrap_or_default();
            if !d.is_empty() {
                ui.label(d);
            }
        }
        if !choosing {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [label_w, 18.0],
                    egui::Label::new(if saving { "Save as:" } else { "Name:" }),
                );
                let text = match &mut self.save {
                    Some(s) => s,
                    None => &mut self.name,
                };
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
                if r.changed() {
                    self.replace = None;
                    self.error = None;
                }
            });
        }
        ui.horizontal(|ui| {
            if let Some((k, f)) = &mut self.export {
                // Export's Format menu: choosing one changes the name's extension.
                ui.add_sized([label_w, 18.0], egui::Label::new("Format:"));
                let list = export_ui::formats(*k);
                let before = *f;
                egui::ComboBox::from_id_salt("export format")
                    .selected_text(list[*f].0)
                    .show_ui(ui, |ui| {
                        for (i, (n, _)) in list.iter().enumerate() {
                            ui.selectable_value(f, i, *n);
                        }
                    });
                if *f != before
                    && let Some(name) = &mut self.save
                {
                    let old = format!(".{}", list[before].1);
                    let stem = name.strip_suffix(old.as_str()).unwrap_or(name).to_owned();
                    *name = format!("{stem}.{}", list[*f].1);
                }
            } else if choosing {
                // As the Mac's Choose a Folder dialog has it.
                if ui
                    .add_enabled(self.new_folder.is_none(), egui::Button::new("New Folder"))
                    .clicked()
                {
                    self.new_folder = Some(untitled_folder(&self.dir));
                }
            } else if self.movie.is_some() {
                // The Mac's dialog has no type menu: every filter applies at once.
            } else {
                ui.add_sized([label_w, 18.0], egui::Label::new("Show:"));
                egui::ComboBox::from_id_salt("file type")
                    .width(260.0)
                    .selected_text(filters[self.filter].label)
                    .show_ui(ui, |ui| {
                        for (i, fl) in filters.iter().enumerate() {
                            ui.selectable_value(&mut self.filter, i, fl.label);
                        }
                    });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ok = if choosing {
                    "Choose"
                } else if saving {
                    "Save"
                } else {
                    "Open"
                };
                let can = choosing
                    || match &self.save {
                        Some(s) => !s.trim().is_empty(),
                        None => !self.name.trim().is_empty(),
                    };
                // The keys are for the question or the new folder's name below, if open.
                let keys = self.replace.is_none() && self.new_folder.is_none();
                let r = ui.add_enabled(can, egui::Button::new(ok));
                if r.clicked() || (keys && r.ok_clicked()) {
                    out = self.confirm();
                }
                let r = ui.button("Cancel");
                if r.clicked() || (keys && r.cancel_clicked()) {
                    cancel = true;
                }
            });
        });
        if let Some(mut name) = self.new_folder.take() {
            let mut keep = true;
            ui.horizontal(|ui| {
                ui.label("Name of new folder:");
                let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(220.0));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if ui.button("Cancel").cancel_clicked() {
                    keep = false;
                } else if ui.button("Create").ok_clicked() {
                    match self.make_folder(&name) {
                        Ok(()) => keep = false,
                        Err(e) => self.error = Some(e),
                    }
                }
            });
            if keep {
                self.new_folder = Some(name);
            }
        }
        if let Some(p) = self.replace.clone() {
            ui.horizontal(|ui| {
                // An uncompressed document's folder: legacy 5.5's words.
                let folder = p
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("xfl"))
                    .then(|| xfl_folder(&p))
                    .flatten()
                    .filter(|d| d.join("DOMDocument.xml").is_file());
                let (text, yes, no) = match folder {
                    Some(d) => (
                        format!(
                            "An exploded XFL document already exists in folder '{}/'.\n\
                             Do you want to replace it ?",
                            d.display()
                        ),
                        "Yes",
                        "No",
                    ),
                    None => (
                        format!(
                            "“{}” already exists. Replace it?",
                            p.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        "Replace",
                        "Don't Replace",
                    ),
                };
                ui.colored_label(ui.visuals().warn_fg_color, text);
                if ui.button(yes).clicked() {
                    out = Some(p);
                }
                if ui.button(no).clicked() {
                    self.replace = None;
                }
            });
        }
        if self.swatches == Some(color::SwatchMenu::Save) {
            ui.weak(
                "Saves a Color Set (.clr); name it .act for a Color Table (solid colours only).",
            );
        }
        ui.add_space(2.0);
        self.cancelled |= cancel;
        out
    }
}

/// The Mac's name for a new folder in `dir`: "untitled folder", else "untitled folder 2"…
fn untitled_folder(dir: &Path) -> String {
    (1..)
        .map(|k| {
            if k == 1 {
                "untitled folder".to_owned()
            } else {
                format!("untitled folder {k}")
            }
        })
        .find(|n| !dir.join(n).exists())
        .unwrap_or_default()
}

fn human_size(n: u64) -> String {
    match n {
        0..1024 => format!("{n} bytes"),
        1024..1_048_576 => format!("{:.0} KB", n as f64 / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", n as f64 / 1_073_741_824.0),
    }
}

fn date(t: std::time::SystemTime) -> String {
    let d: chrono::DateTime<chrono::Local> = t.into();
    d.format("%Y-%m-%d %H:%M").to_string()
}

/// The drives there are (`C:\\`), looked for again every few seconds. Each is asked on a thread of
/// its own: a network drive that is away answers late.
#[cfg(windows)]
fn drives() -> Vec<PathBuf> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static FOUND: Mutex<[bool; 26]> = Mutex::new([false; 26]);
    static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
    let drive = |i: usize| PathBuf::from(format!("{}:\\", char::from(b'A' + i as u8)));
    if let Ok(mut asked) = ASKED.lock()
        && asked.is_none_or(|t| t.elapsed() > Duration::from_secs(10))
    {
        *asked = Some(Instant::now());
        for i in 0..26 {
            std::thread::spawn(move || {
                let there = drive(i).is_dir();
                if let Ok(mut f) = FOUND.lock() {
                    f[i] = there;
                }
            });
        }
    }
    let found = FOUND.lock().map(|f| *f).unwrap_or_default();
    (0..26).filter(|&i| found[i]).map(drive).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_list_keeps_ten_newest_first() {
        let mut v = Vec::new();
        for i in 0..12 {
            push_front(&mut v, Path::new(&format!("/a/{i}.fla")));
        }
        push_front(&mut v, Path::new("/a/5.fla"));
        assert_eq!(v.len(), RECENT_MAX);
        assert_eq!(v[0], Path::new("/a/5.fla"));
        assert_eq!(v[1], Path::new("/a/11.fla"));
        assert_eq!(v.iter().filter(|p| *p == Path::new("/a/5.fla")).count(), 1);
    }

    #[test]
    fn new_folder_is_made_and_selected() {
        let dir = std::env::temp_dir().join(format!("fd-newfolder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("untitled folder")).unwrap();
        let mut d = OpenDialog {
            browse: Some(ide_jsfl::files::Browse {
                kind: ide_jsfl::files::BrowseKind::Folder,
                title: String::new(),
            }),
            ..OpenDialog::at(dir.clone())
        };
        assert_eq!(untitled_folder(&dir), "untitled folder 2");
        assert!(d.make_folder("untitled folder").is_err());
        assert!(d.make_folder("a/b").is_err());
        d.make_folder(" Made ").unwrap();
        assert!(dir.join("Made").is_dir());
        // Selected, so Choose returns it.
        assert_eq!(d.confirm(), Some(dir.join("Made")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_names_get_the_extension() {
        let mut d = OpenDialog::at(PathBuf::from("/tmp"));
        d.save = Some("movie".into());
        assert_eq!(d.save_path().unwrap(), Path::new("/tmp/movie.fla"));
        // Export profile…: an .xml file.
        let profile = OpenDialog {
            save: Some("Web".into()),
            profile: Some(true),
            ..OpenDialog::at("/tmp".into())
        };
        assert_eq!(profile.save_path().unwrap(), Path::new("/tmp/Web.xml"));
        d.save = Some("movie.FLA".into());
        assert_eq!(d.save_path().unwrap(), Path::new("/tmp/movie.FLA"));
        d.swatches = Some(color::SwatchMenu::Save);
        d.save = Some("c".into());
        assert_eq!(d.save_path().unwrap(), Path::new("/tmp/c.clr"));
        d.save = Some("c.act".into());
        assert_eq!(d.save_path().unwrap(), Path::new("/tmp/c.act"));
    }

    #[test]
    fn filters_match_extensions_and_xfl() {
        let e = |name: &str, dir: bool, xfl: bool| Entry {
            path: PathBuf::from(name),
            name: name.into(),
            ext: Path::new(name)
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase()),
            dir,
            xfl,
            size: 0,
            modified: None,
        };
        let d = OpenDialog::at(PathBuf::new());
        let fs = d.filters();
        assert!(fs[0].accepts(&e("a.FLA", false, false)));
        assert!(fs[0].accepts(&e("a.swf", false, false)));
        assert!(fs[0].accepts(&e("doc", true, true)));
        assert!(!fs[0].accepts(&e("a.png", false, false)));
        assert!(!fs[1].accepts(&e("doc", true, true)));
        assert!(fs.last().unwrap().accepts(&e("a.png", false, false)));
        // Import Video ▸ Browse…: legacy 5.5's Enable menu.
        let v = OpenDialog {
            import: Some(true),
            video: true,
            ..OpenDialog::at(PathBuf::new())
        };
        let fs = v.filters();
        assert_eq!(fs.len(), 6);
        for (i, yes, no) in [
            (0, "a.mp4", "a.webm"),
            (0, "a.avi", "a.mkv"),
            (1, "a.f4v", "a.mp4"),
            (2, "a.m4v", "a.mov"),
            (3, "a.mov", "a.mp4"),
            (4, "a.3g2", "a.flv"),
        ] {
            assert!(fs[i].accepts(&e(yes, false, false)), "{i} {yes}");
            assert!(!fs[i].accepts(&e(no, false, false)), "{i} {no}");
        }
    }
}
