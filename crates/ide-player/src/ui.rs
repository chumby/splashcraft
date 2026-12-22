//! Test Movie's UI backend: the movie's mouse cursor and clipboard go through the app (egui),
//! and device fonts (`_sans`, `_serif`, `_typewriter`, and fonts named but not embedded)
//! come from the app's font database, as the authoring tool's player takes the system's.
//! `FileReference`'s file dialogs are the app's: the movie's request waits in [`UiState`]
//! until the app answers it ([`crate::RufflePlayer::answer_file`]).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chrono::{DateTime, Utc};

use ruffle_core::backend::ui::{
    DialogResultFuture, FileDialogResult, FileDialogSelection, FileFilter, FontDefinition,
    FullscreenError, LanguageIdentifier, MouseCursor, MultiDialogResultFuture,
    MultiFileDialogResult, US_ENGLISH, UiBackend,
};
use ruffle_core::font::{FontFileData, FontQuery};
use url::Url;

/// A font file for a device font: its bytes and the face's index in it.
#[derive(Debug)]
pub struct DeviceFont {
    pub data: Vec<u8>,
    pub index: u32,
}

/// Looks a device font up by name (`_sans` and the other device names included), bold and
/// italic.
pub type DeviceFonts = std::sync::Arc<dyn Fn(&str, bool, bool) -> Option<DeviceFont> + Send + Sync>;

/// What the movie asks of the app's window, read by the app each frame.
#[derive(Debug, Clone)]
pub struct UiState {
    pub cursor: MouseCursor,
    pub mouse_visible: bool,
    /// Text the movie copied (`System.setClipboard`, Copy in a text field), for the app to
    /// put on the system clipboard.
    pub copied: Option<String>,
    /// The clipboard as last pasted into the movie: what its Paste reads.
    pub clipboard: String,
    /// A file dialog the movie asked for, not yet taken by the app.
    pub file_request: Option<FileRequest>,
    /// Where the open dialog's answer goes (the files chosen; none: cancelled). Set while a dialog
    /// is open: a second one is refused (legacy 5.5's error 2041).
    pub file_reply: Option<async_channel::Sender<Vec<PathBuf>>>,
}

/// A file dialog `FileReference` asks for, titled as legacy 5.5's Test Movie titles it on the Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRequest {
    /// `browse()` (`FileReferenceList.browse()`: `multiple`): the files the filters allow,
    /// all of them together (their extensions, lower case; empty: any file).
    Open {
        extensions: Vec<String>,
        multiple: bool,
    },
    /// `save()`: the name offered.
    Save { name: String },
}

impl FileRequest {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Open {
                multiple: false, ..
            } => "Select file to upload by localhost",
            Self::Open { multiple: true, .. } => "Select file(s) to upload by localhost",
            Self::Save { .. } => "Select location for download by localhost",
        }
    }

    /// Whether the dialog lets `name` be chosen.
    pub fn accepts(&self, name: &str) -> bool {
        match self {
            Self::Open { extensions, .. } => {
                extensions.is_empty()
                    || std::path::Path::new(name)
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| extensions.iter().any(|x| x.eq_ignore_ascii_case(e)))
            }
            Self::Save { .. } => true,
        }
    }
}

/// The extensions `filters` allow: `"*.png;*.jpg"` gives `png`, `jpg`; a filter of any
/// file (`*` or `*.*`) allows everything (none listed).
fn extensions(filters: &[FileFilter]) -> Vec<String> {
    let mut out = Vec::new();
    for f in filters {
        for pat in f.extensions.split(';') {
            let pat = pat.trim();
            if pat == "*" || pat == "*.*" {
                return Vec::new();
            }
            if let Some(e) = pat.strip_prefix("*.")
                && !e.is_empty()
            {
                out.push(e.to_ascii_lowercase());
            }
        }
    }
    out
}

/// A file chosen in a file dialog: its bytes as read then (opening) or what is written to it
/// (saving).
struct Picked {
    path: PathBuf,
    data: Vec<u8>,
    meta: Option<std::fs::Metadata>,
}

impl Picked {
    fn read(path: PathBuf) -> Self {
        let data = std::fs::read(&path).unwrap_or_default();
        let meta = std::fs::metadata(&path).ok();
        Self { path, data, meta }
    }
}

impl FileDialogSelection for Picked {
    fn creation_time(&self) -> Option<DateTime<Utc>> {
        self.meta
            .as_ref()
            .and_then(|m| m.created().ok())
            .map(DateTime::<Utc>::from)
    }

    fn modification_time(&self) -> Option<DateTime<Utc>> {
        self.meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .map(DateTime::<Utc>::from)
    }

    fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn size(&self) -> Option<u64> {
        Some(self.data.len() as u64)
    }

    /// The Mac file type, which legacy 5.5's Test Movie gives as null.
    fn file_type(&self) -> Option<String> {
        None
    }

    fn contents(&self) -> &[u8] {
        &self.data
    }

    fn write_and_refresh(&mut self, data: &[u8]) {
        if let Err(e) = std::fs::write(&self.path, data) {
            log::warn!(target: "test_movie", "{}: {e}", self.path.display());
        }
        self.data = data.to_vec();
        self.meta = std::fs::metadata(&self.path).ok();
    }
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            cursor: MouseCursor::Arrow,
            mouse_visible: true,
            copied: None,
            clipboard: String::new(),
            file_request: None,
            file_reply: None,
        }
    }
}

pub struct Ui {
    state: Rc<RefCell<UiState>>,
    fonts: Option<DeviceFonts>,
}

impl Ui {
    pub fn new(state: Rc<RefCell<UiState>>, fonts: Option<DeviceFonts>) -> Self {
        Self { state, fonts }
    }

    /// Asks the app for `request`; the files it answers with (`None`: a dialog is open
    /// already).
    fn ask(&self, request: FileRequest) -> Option<async_channel::Receiver<Vec<PathBuf>>> {
        let mut s = self.state.borrow_mut();
        if s.file_reply.as_ref().is_some_and(|r| !r.is_closed()) {
            return None;
        }
        let (tx, rx) = async_channel::bounded(1);
        s.file_request = Some(request);
        s.file_reply = Some(tx);
        Some(rx)
    }
}

impl UiBackend for Ui {
    fn mouse_visible(&self) -> bool {
        self.state.borrow().mouse_visible
    }

    fn set_mouse_visible(&mut self, visible: bool) {
        self.state.borrow_mut().mouse_visible = visible;
    }

    fn set_mouse_cursor(&mut self, cursor: MouseCursor) {
        self.state.borrow_mut().cursor = cursor;
    }

    fn clipboard_content(&mut self) -> String {
        self.state.borrow().clipboard.clone()
    }

    fn set_clipboard_content(&mut self, content: String) {
        let mut s = self.state.borrow_mut();
        s.clipboard.clone_from(&content);
        s.copied = Some(content);
    }

    fn set_fullscreen(&mut self, _is_full: bool) -> Result<(), FullscreenError> {
        Ok(())
    }

    fn display_root_movie_download_failed_message(&self, _invalid_swf: bool, error: String) {
        log::warn!(target: "test_movie", "movie not loaded: {error}");
    }

    fn message(&self, message: &str) {
        log::info!(target: "test_movie", "{message}");
    }

    fn open_virtual_keyboard(&self) {}

    fn close_virtual_keyboard(&self) {}

    fn language(&self) -> LanguageIdentifier {
        US_ENGLISH.clone()
    }

    fn display_unsupported_video(&self, url: Url) {
        log::warn!(target: "test_movie", "unsupported video: {url}");
    }

    fn load_device_font(&self, query: &FontQuery, register: &mut dyn FnMut(FontDefinition)) {
        let Some(fonts) = &self.fonts else { return };
        if let Some(f) = fonts(&query.name, query.is_bold, query.is_italic) {
            register(FontDefinition::FontFile {
                name: query.name.clone(),
                is_bold: query.is_bold,
                is_italic: query.is_italic,
                data: FontFileData::new(f.data),
                index: f.index,
            });
        }
    }

    fn sort_device_fonts(
        &self,
        _query: &FontQuery,
        _register: &mut dyn FnMut(FontDefinition),
    ) -> Vec<FontQuery> {
        Vec::new()
    }

    fn display_file_open_dialog(&mut self, filters: Vec<FileFilter>) -> Option<DialogResultFuture> {
        let rx = self.ask(FileRequest::Open {
            extensions: extensions(&filters),
            multiple: false,
        })?;
        Some(Box::pin(async move {
            Ok(
                match rx.recv().await.ok().and_then(|v| v.into_iter().next()) {
                    Some(path) => FileDialogResult::Selection(Box::new(Picked::read(path))),
                    None => FileDialogResult::Canceled,
                },
            )
        }))
    }

    fn display_file_open_dialog_multiple(
        &mut self,
        filters: Vec<FileFilter>,
    ) -> Option<MultiDialogResultFuture> {
        let rx = self.ask(FileRequest::Open {
            extensions: extensions(&filters),
            multiple: true,
        })?;
        Some(Box::pin(async move {
            Ok(match rx.recv().await {
                Ok(v) if !v.is_empty() => MultiFileDialogResult::Selection(
                    v.into_iter()
                        .map(|p| Box::new(Picked::read(p)) as Box<dyn FileDialogSelection>)
                        .collect(),
                ),
                _ => MultiFileDialogResult::Canceled,
            })
        }))
    }

    fn close_file_dialog(&mut self) {
        let mut s = self.state.borrow_mut();
        s.file_reply = None;
        s.file_request = None;
    }

    fn display_file_save_dialog(
        &mut self,
        file_name: String,
        _title: String,
    ) -> Option<DialogResultFuture> {
        let rx = self.ask(FileRequest::Save { name: file_name })?;
        Some(Box::pin(async move {
            Ok(
                match rx.recv().await.ok().and_then(|v| v.into_iter().next()) {
                    Some(path) => FileDialogResult::Selection(Box::new(Picked {
                        path,
                        data: Vec::new(),
                        meta: None,
                    })),
                    None => FileDialogResult::Canceled,
                },
            )
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruffle_core::font::FontType;

    /// A device font is looked up by the name, bold and italic asked for and registered
    /// under that name; an unknown one registers nothing.
    #[test]
    fn device_fonts_come_from_the_app() {
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = asked.clone();
        let fonts: DeviceFonts = std::sync::Arc::new(move |name: &str, bold, italic| {
            seen.lock().unwrap().push((name.to_owned(), bold, italic));
            (name == "_sans").then(|| DeviceFont {
                data: vec![0; 4],
                index: 2,
            })
        });
        let ui = Ui::new(Rc::default(), Some(fonts));
        let mut got = Vec::new();
        for name in ["_sans", "Nothing"] {
            let q = FontQuery::new(FontType::Device, name.into(), true, false);
            ui.load_device_font(&q, &mut |d| {
                if let FontDefinition::FontFile {
                    name,
                    is_bold,
                    index,
                    ..
                } = d
                {
                    got.push((name, is_bold, index));
                }
            });
        }
        assert_eq!(got, [("_sans".to_owned(), true, 2)]);
        assert_eq!(asked.lock().unwrap().len(), 2);
    }

    /// What the movie copies is kept for the app and is what its Paste reads back.
    #[test]
    fn clipboard_goes_through_the_app() {
        let state = Rc::new(RefCell::new(UiState::default()));
        let mut ui = Ui::new(state.clone(), None);
        ui.set_clipboard_content("hello".into());
        assert_eq!(state.borrow_mut().copied.take().as_deref(), Some("hello"));
        state.borrow_mut().clipboard = "pasted".into();
        assert_eq!(ui.clipboard_content(), "pasted");
    }
}
