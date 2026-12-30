//! The commands menus, keys and panels give, and running them.

use crate::*;

/// View ▸ Go To: a scene by place, or by its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoTo {
    First,
    Previous,
    Next,
    Last,
    Scene(usize),
}

/// View ▸ Magnification's fitting commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Magnify {
    Window,
    Frame,
    All,
}

/// Requests from menus and keys, handled after drawing.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Command {
    Open,
    /// File ▸ Publish: the SWF written where Publish Settings say.
    Publish,
    /// File ▸ Export ▸ Export Image… or Export Movie….
    Export(export_ui::Kind),
    /// File ▸ Export ▸ Export Selection… (FXG).
    ExportSelection,
    /// File ▸ Publish Settings…
    PublishSettings,
    /// Preferences ▸ Warnings: warning `i` back on (legacy 5.5's feature alert closing).
    WarningOn(usize),
    /// File ▸ ActionScript Settings… (and the Properties panel's Script wrench).
    ScriptSettings,
    /// Properties ▸ Document ▸ Class's pencil: the class's file, or a new class.
    EditDocumentClass,
    /// Properties ▸ Document ▸ Class typed.
    SetDocumentClass(String),
    /// Properties ▸ Document ▸ SWF HISTORY's Log.
    SwfLog,
    /// Properties ▸ CUE POINTS: Import ActionScript Cue Points (`None`) or Export Cue Points
    /// (this file text): the file dialog.
    CuePointsFile(Option<String>),
    /// Commands ▸ Copy Font Name for ActionScript: the selected text's font.
    CopyFontName,
    /// Commands ▸ Copy Motion as XML.
    CopyMotionXml,
    /// Commands ▸ Export Motion XML (`true`) or Import Motion XML: the file dialog.
    MotionXmlFile(bool),
    /// Properties ▸ Content Path's folder button: the file dialog for a video.
    ContentPathFile,
    /// Control ▸ Test Movie (Ctrl+Enter): publish and play in the embedded player.
    TestMovie,
    /// Commands ▸ Run Command…: pick a JSFL script.
    PickScript,
    /// Commands ▸ Manage Saved Commands…: rename or delete saved commands.
    ManageCommands,
    /// History ▸ Copy Steps.
    CopySteps,
    /// History ▸ Replay Steps.
    ReplaySteps,
    /// Edit ▸ Repeat after it: the step's name and the script replayed.
    ReplayScript(String, String),
    /// History ▸ Clear History.
    ClearHistory,
    /// History ▸ Save As Command, under this name.
    SaveSteps(String),
    /// Runs a JSFL script file on the document (PLAN §12a).
    RunScript(std::path::PathBuf),
    Close,
    Quit,
    /// Edit ▸ Cut, Copy (the selection to the app's clipboard).
    Cut,
    Copy,
    /// Edit ▸ Paste in Center (true) or Paste in Place.
    Paste(bool),
    ZoomIn,
    ZoomOut,
    Zoom(f64),
    /// View ▸ Magnification's Fit in Window, Show Frame and Show All.
    Magnify(Magnify),
    /// View ▸ Preview Mode.
    Preview(session::PreviewMode),
    /// Modify ▸ Transform ▸ Distort / Envelope / Scale / Rotate and Skew: the Free Transform
    /// tool with that modifier.
    TransformMode {
        distort: bool,
        envelope: bool,
        scale: bool,
        rotate: bool,
    },
    /// Edit ▸ Edit Symbols / Edit Document.
    EditSymbols,
    /// View ▸ Go To.
    GoTo(GoTo),
    /// View ▸ Pasteboard, Hide Edges, Show Tab Order.
    TogglePasteboard,
    ToggleHideEdges,
    ToggleTabOrder,
    /// Modify ▸ Shape ▸ Advanced Smooth… / Advanced Straighten…: their dialogs.
    AdvancedSmoothDialog,
    AdvancedStraightenDialog,
    /// Window ▸ Duplicate Window.
    DuplicateWindow,
    /// Edit ▸ Duplicate.
    Duplicate,
    PlayStop,
    Rewind,
    /// A blank ActionScript 3.0 document at once (what OK on New Document's defaults
    /// makes; tests use it).
    #[cfg_attr(not(test), allow(dead_code))]
    New,
    Save,
    SaveAs,
    DocumentSettings,
    Undo,
    Redo,
    /// Undo back to (and including) History step `n` (0 = first).
    UndoTo(usize),
    Nudge(f64, f64),
    /// The selection moved from Properties: a step of its own.
    MoveBy(f64, f64),
    Tool(session::Tool),
    /// Tab / Shift-Tab: select the next / previous object.
    TabSelect(bool),
    /// Workspace Accessibility's Forward (true) / Backward Panel Focus (⌘F6, ⇧⌘F6).
    PanelFocus(bool),
    /// Workspace Accessibility's Select Stage (⌥⌘Home): nothing selected, the stage
    /// focused, as a click on the stage.
    SelectStage,
    /// Delete the selection (elements, or a part of a shape).
    Delete,
    /// Object Drawing mode on or off (J).
    ToggleObjectDrawing,
    /// The 3D tools' Global Transform option (D).
    ToggleGlobal3D,
    /// Modify ▸ Shape ▸ Convert Lines to Fills.
    ConvertLinesToFills,
    /// File ▸ Import to Stage (true) or to Library (false).
    Import(bool),
    /// File ▸ Import ▸ Import Video: the wizard, its video picked on its first page.
    ImportVideo,
    /// File ▸ Import ▸ Import WebAssembly….
    ImportWasm,
    /// Modify ▸ Convert to Symbol (F8) and Symbol ▸ Swap Symbol: open their dialogs.
    ConvertToSymbol,
    SwapSymbol,
    /// Modify ▸ Bitmap ▸ Swap Bitmap: its dialog.
    SwapBitmap,
    /// Modify ▸ Symbol ▸ Duplicate Symbol: its dialog.
    DuplicateSymbol,
    /// Modify ▸ Arrange ▸ Lock and Unlock All.
    Lock,
    UnlockAll,
    /// The stage menu's Show in Library.
    ShowInLibrary,
    /// View ▸ Guides ▸ Edit Guides… and View ▸ Snapping ▸ Edit Snapping…: their dialogs.
    EditGuides,
    EditSnapping,
    /// File ▸ File Info…: its dialog.
    FileInfo,
    /// Modify ▸ Convert to Bitmap.
    ConvertToBitmap,
    /// Modify ▸ Bitmap ▸ Trace Bitmap…: its dialog.
    TraceBitmap,
    /// A command on one layer's frame (the stage menu's motion commands).
    AtFrame(usize, u32, Box<Command>),
    /// Find Next Link (`true`) or Find Previous Link.
    FindLink(bool),
    /// Text ▸ Scrollable, toggled.
    ToggleScrollable,
    /// The video instance menu's Swap Video…: its dialog.
    SwapVideo,
    /// Modify ▸ Group, Ungroup, Break Apart.
    Group,
    Ungroup,
    BreakApart,
    /// Modify ▸ Combine Objects.
    Combine(ide_command::Combine),
    /// Modify ▸ Combine Objects ▸ Delete Envelope.
    DeleteEnvelope,
    /// Modify ▸ Shape ▸ Expand Fill (false) or Soften Fill Edges (true): open its dialog.
    ShapeDialog(bool),
    /// Modify ▸ Shape ▸ Optimize: open its dialog.
    OptimizeDialog,
    /// Modify ▸ Shape ▸ Add Shape Hint.
    AddShapeHint,
    /// Modify ▸ Shape ▸ Remove All Hints.
    RemoveAllHints,
    /// The hint menu's Remove Hint (this hint's key).
    RemoveShapeHint(u32),
    /// View ▸ Show Shape Hints.
    ToggleShapeHints,
    /// Modify ▸ Arrange.
    Arrange(ide_command::Arrange),
    /// Modify ▸ Align and the Align panel (to the stage if its To Stage is on).
    Align(ide_command::align::Op),
    /// Modify ▸ Align ▸ Align to Stage.
    AlignToStage,
    /// Modify ▸ Timeline ▸ Distribute to Layers.
    DistributeToLayers,
    /// Timeline frame commands (Insert, Edit and Modify ▸ Timeline; tweens).
    Frames(session::FrameAction),
    /// Layer commands.
    Layer(session::LayerAction),
    /// Edit ▸ Timeline ▸ Select All Frames.
    SelectAllFrames,
    /// Edit ▸ Select All (Ctrl+A): the frame's elements (with Edit Multiple Frames, those of
    /// every frame between the onion markers).
    SelectAll,
    /// Edit ▸ Deselect All (Ctrl+Shift+A).
    DeselectAll,
    /// Edit ▸ Find and Replace (Ctrl+F): its panel.
    FindAndReplace,
    /// Edit ▸ Find Next (F3).
    FindNext,
    /// Control ▸ Enable Simple Buttons (Ctrl+Alt+B).
    SimpleButtons,
    /// Control ▸ Test Scene (Ctrl+Alt+Enter): the current scene alone in Test Movie's
    /// window.
    TestScene,
    /// Control ▸ Clear Publish Cache (SplashCraft keeps none), and with true Test Movie.
    ClearPublishCache(bool),
    /// Control ▸ Loop Playback (0), Play All Scenes (1), Enable Simple Frame Actions (2),
    /// Mute Sounds (3): switched on or off.
    PlayOption(u8),
    /// The Swatches panel's menu.
    SwatchMenu(color::SwatchMenu),
    /// A Text menu command from its keyboard shortcut.
    TextOp(properties::TextOp),
    /// Text ▸ Font Embedding, a font symbol selected (or a new one added: `None` with
    /// `true`, the Library's New Font).
    FontEmbedding(Option<String>, bool),
    /// Text ▸ Check Spelling.
    CheckSpelling,
    /// Text ▸ Spelling Setup.
    SpellingSetup,
    /// View ▸ Grid ▸ Show Grid, View ▸ Snapping ▸ Snap to Grid / Pixels / Objects.
    ToggleView(ViewToggle),
    /// View ▸ Grid ▸ Edit Grid: open its dialog.
    EditGrid,
    /// Insert ▸ New Symbol (Ctrl+F8): open its dialog.
    NewSymbol,
    /// The Library's New Video: open Video Properties.
    NewVideo,
    /// Modify ▸ Timeline ▸ Layer Properties: its dialog on the current layer.
    LayerProperties,
    /// Library ▸ Properties: open Symbol Properties for this symbol.
    SymbolProperties(String),
    /// A Library panel command.
    Library(session::LibraryAction),
    /// Window ▸ Tools (Ctrl+F2): show or hide the Tools panel.
    ToggleTools,
    /// Window ▸ Align, Color, Info, …: show that panel's tab (see [`PANEL_TABS`]).
    ShowPanel(usize),
    /// Window ▸ Other Panels ▸ a Window SWF panel (its file name without ".swf").
    ShowSwfPanel(String),
    /// Something asked for in the Info, Transform or Scene panel.
    Panel(panels::Act),
    /// Window ▸ Timeline, Output, Compiler Errors: the bottom dock's tab.
    ShowBottom(usize),
    /// Window ▸ Hide Panels (F4): hide every panel, or show them again.
    HidePanels,
    /// Window ▸ Workspace ▸ <name>: switch to that workspace.
    Workspace(String),
    /// Window ▸ Workspace ▸ Reset: the workspace as it was saved (or built in).
    ResetWorkspace,
    /// Window ▸ Workspace ▸ New Workspace…
    NewWorkspace,
    /// Window ▸ Workspace ▸ Manage Workspaces…: the dialog.
    ManageWorkspaces,
    /// Window ▸ Toolbars ▸ Edit Bar: show or hide the bar above the stage.
    ToggleEditBar,
    /// Window ▸ Toolbars ▸ Controller.
    ToggleController,
    /// The Output panel's Save to File…
    SaveOutput,
    /// The Compiler Errors panel's Go to Source and Save to File.
    CompilerErrors(output::ErrorsAct),
    /// The Motion Editor asked for something.
    Motion(motion_editor::MotionAct),
    /// The Code Snippets panel's Add to Current Frame.
    AddSnippet(snippets::Snippet),
    /// The Code Snippets panel's Options menu: Edit, Import, Export, Help.
    Snippets(snippets::SnippetAct),
    /// The Motion Presets panel asked for something.
    Preset(motion_presets::PresetAct),
    /// A motion span's Save as Motion Preset…: legacy 5.5's Save Preset As dialog.
    SaveSpanPreset,
    /// Library ▸ Edit with…: pick an application for this item's source file.
    EditWith(String),
    /// A bitmap's, sound's or video's Edit ("Edit with <application>"): its source file opened with
    /// the system's application for it.
    EditSource(String),
    /// Library ▸ Edit Class: this item's class file opened (made from the template first).
    EditClass(String),
    /// Library ▸ Component Definition… on this symbol.
    ComponentDefinition(String),
    /// Library ▸ Runtime Shared Library URL….
    SharedLibraryUrl,
    /// Library ▸ Export SWF…: this symbol's timeline published on its own.
    ExportSymbolSwf(String),
    /// Library ▸ Export SWC File…: this symbol as a component SWC.
    ExportSymbolSwc(String),
    /// Library ▸ Convert to Compiled Clip.
    ConvertToCompiledClip(String),
    /// Library ▸ Properties… on a bitmap: Bitmap Properties.
    BitmapProperties(String),
    /// Library ▸ Properties… on a video: Video Properties.
    VideoProperties(String),
    /// Library ▸ Properties… on a compiled clip: its linkage.
    ClipProperties(String),
    /// Library ▸ Update… on symbols shared at authortime: Update Library Items.
    UpdateSymbols(Vec<String>),
    /// Help ▸ About SplashCraft.
    About,
    /// Edit ▸ Preferences….
    Preferences,
    /// Edit ▸ Keyboard Shortcuts…, Customize Tools Panel…, Font Mapping….
    KeyboardShortcuts,
    CustomizeTools,
    FontMapping,
    /// Help ▸ SplashCraft Help (F1).
    Help,
    /// Library ▸ Paste: items copied from that document (as it was) into this one.
    LibraryPaste(DocRef, Vec<String>),
    /// Library ▸ Duplicate…: the Duplicate Symbol dialog on this symbol.
    LibraryDuplicate(String),
    /// Library ▸ Move to…: the Move to folder… dialog for these items.
    LibraryMoveTo(Vec<String>),
    /// Library items dragged to a folder where a name is taken: Resolve Library Conflict.
    LibraryMoveAsk(String, Vec<String>),
    /// Library ▸ Update… on bitmaps and sounds: Update Library Items.
    UpdateMedia(Vec<String>),
    /// A Library panel showing another open document (its window group): an item change
    /// there.
    LibraryIn(u64, session::LibraryAction),
    /// Make that open document (window group) the active one.
    ToDocument(u64),
    /// The Library panel's New library panel button.
    NewLibraryPanel,
    /// An FLVPlayback instance's stage menu item (the selected one).
    Video(flv_stage::VideoAct),
    /// Edit ▸ Timeline ▸ Copy Motion as ActionScript 3.0.
    CopyMotionAs3,
    /// A Window menu panel item: shows the panel, or hides it when it shows.
    TogglePanel(usize),
    /// File ▸ Import ▸ Open External Library…: pick an FLA.
    OpenExternalLibrary,
    /// Window ▸ Common Libraries ▸ …: open that library.
    OpenLibraryFile(std::path::PathBuf),
    /// File ▸ Open Recent: a recent document.
    OpenRecent(std::path::PathBuf),
    /// File ▸ New…: the New Document dialog.
    NewDialog,
    /// File ▸ Close All.
    CloseAll,
    /// A document tab (or Window menu item) clicked: that document becomes active.
    SwitchDocument(usize),
    /// A document tab's close button.
    CloseDocument(usize),
    /// Ctrl+Tab (false) / Ctrl+Shift+Tab (true): the next or previous document.
    NextDocument(bool),
    /// File ▸ Save All.
    SaveAll,
    /// File ▸ Save as Template….
    SaveAsTemplate,
    /// File ▸ Revert: back to the saved file, once confirmed.
    Revert,
    /// File ▸ Publish Preview ▸ …: publish, then show that format.
    PublishPreview(Preview),
    /// An external library window or the Components panel asked for something.
    Lib(extlib::LibAct),
    /// The Controller's Stop.
    Stop,
    /// View ▸ Guides ▸ Clear Guides.
    ClearGuides,
    /// Modify ▸ Transform (rotate, flip, Remove Transform).
    Transform(ide_command::transform::Op),
    /// Modify ▸ Transform ▸ Scale and Rotate: open its dialog.
    ScaleRotateDialog,
    /// Modify ▸ Shape ▸ Smooth, Straighten (no dialog).
    Shape(ide_command::ShapeOp),
    End,
    Step(i64),
    Scene(usize),
    EditSymbol(String),
    /// Edit ▸ Edit in Place (the selected instance), Edit Selected (its symbol on its own),
    /// Edit All (back to the scene).
    EditInPlace,
    EditSelected,
    EditAll,
    ExitTo(usize),
    /// Edit in New Window: a symbol in a new window (tab) on the same document; `None` the
    /// selected instance's (the stage menu), else the named one (the Movie Explorer's).
    EditInNewWindow(Option<String>),
    /// The stage menu's Set (`true`) and Reset Transformation Point (the 3D centre point).
    CentrePoint3D(bool),
}

/// A View menu setting that toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewToggle {
    Rulers,
    ShowGuides,
    SnapToGuides,
    ShowGrid,
    SnapToGrid,
    SnapToPixels,
    SnapToObjects,
    LockGuides,
    SnapAlign,
}

/// File ▸ Publish Preview's formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Preview {
    Default,
    Swf,
    Html,
    Gif,
    Jpeg,
    Png,
    Projector,
}

impl Preview {
    /// The submenu's formats after Default, in legacy 5.5's order, with their Publish Settings
    /// format keys.
    pub(crate) const FORMATS: [(Preview, &'static str, &'static [&'static str]); 6] = [
        (Preview::Swf, "SWF", &["flash"]),
        (Preview::Html, "HTML", &["html"]),
        (Preview::Gif, "GIF", &["gif"]),
        (Preview::Jpeg, "JPEG", &["jpeg"]),
        (Preview::Png, "PNG", &["png"]),
        (
            Preview::Projector,
            "Projector",
            &["projectorWin", "projectorMac"],
        ),
    ];

    /// Which formats `doc`'s Publish Settings tick.
    pub(crate) fn ticked(doc: &ide_model::Document) -> Vec<(Preview, &'static str, bool)> {
        use ide_command::publish_settings as ps;
        let on = |key: &str| {
            doc.publish_settings
                .as_ref()
                .is_some_and(|x| ps::get_or(x, ps::FORMAT_GROUP, key, "0") == "1")
        };
        Self::FORMATS
            .iter()
            // Projectors are deferred (§9): their item stays greyed and Default skips them.
            .map(|(p, label, keys)| {
                let on = *p != Preview::Projector && keys.iter().any(|k| on(k));
                (*p, *label, on)
            })
            .collect()
    }

    /// What Default previews: HTML when it is ticked, else the first ticked format.
    pub(crate) fn default_of(
        ticked: &[(Preview, &'static str, bool)],
    ) -> Option<(Preview, &'static str)> {
        ticked
            .iter()
            .find(|t| t.0 == Preview::Html && t.2)
            .or_else(|| ticked.iter().find(|t| t.2))
            .map(|t| (t.0, t.1))
    }
}

/// A Library panel's request as a command.
pub(crate) fn lib_command(a: library::Action) -> Command {
    match a {
        library::Action::Edit(name) => Command::EditSymbol(name),
        library::Action::Lib(a) => Command::Library(a),
        library::Action::NewSymbol => Command::NewSymbol,
        library::Action::NewVideo => Command::NewVideo,
        library::Action::Properties(n) => Command::SymbolProperties(n),
        library::Action::FontEmbedding(n, add) => Command::FontEmbedding(n, add),
        library::Action::EditWith(n) => Command::EditWith(n),
        library::Action::EditSource(n) => Command::EditSource(n),
        library::Action::EditClass(n) => Command::EditClass(n),
        library::Action::ComponentDefinition(n) => Command::ComponentDefinition(n),
        library::Action::SharedLibraryUrl => Command::SharedLibraryUrl,
        library::Action::ExportSwf(n) => Command::ExportSymbolSwf(n),
        library::Action::ExportSwc(n) => Command::ExportSymbolSwc(n),
        library::Action::ConvertToCompiledClip(n) => Command::ConvertToCompiledClip(n),
        library::Action::BitmapProperties(n) => Command::BitmapProperties(n),
        library::Action::VideoProperties(n) => Command::VideoProperties(n),
        library::Action::ClipProperties(n) => Command::ClipProperties(n),
        library::Action::UpdateSymbols(n) => Command::UpdateSymbols(n),
        library::Action::UpdateMedia(n) => Command::UpdateMedia(n),
        library::Action::Duplicate(n) => Command::LibraryDuplicate(n),
        library::Action::MoveTo(n) => Command::LibraryMoveTo(n),
        library::Action::MoveAsk(f, n) => Command::LibraryMoveAsk(f, n),
        library::Action::Import(from, names) => {
            Command::Lib(extlib::LibAct::ToLibrary { from, names })
        }
        library::Action::Paste(src, names) => Command::LibraryPaste(DocRef(src), names),
    }
}

impl App {
    /// Runs a command; one that makes a History step becomes the one Edit ▸ Repeat runs again
    /// (legacy 5.5's).
    pub(crate) fn run(&mut self, ctx: &egui::Context, c: Command) {
        // A script being typed is in before a command looks at the document.
        self.commit_script();
        let mark = |app: &App| app.session.as_ref().map(|s| (s.id, s.history.position()));
        let before = mark(self);
        let repeatable = !matches!(
            c,
            Command::Undo
                | Command::Redo
                | Command::UndoTo(_)
                | Command::ReplaySteps
                | Command::ReplayScript(..)
                | Command::RunScript(_)
                | Command::Revert
                | Command::ClearHistory
        );
        self.run_command(ctx, c.clone());
        if repeatable
            && let Some(after) = mark(self)
            && before.is_some_and(|b| b.0 == after.0 && after.1 > b.1)
        {
            self.repeat = Some((after.0, after.1, c));
        }
    }

    /// The step Edit ▸ Repeat would run again: the last one, made by a command, with nothing
    /// to redo.
    pub(crate) fn repeat_label(&self) -> Option<String> {
        let s = self.session.as_ref()?;
        let (id, len, _) = self.repeat.as_ref()?;
        (*id == s.id && *len == s.history.position() && s.history.undone().is_empty())
            .then(|| s.history.done().last().map(|x| x.label.clone()))
            .flatten()
    }

    pub(crate) fn run_command(&mut self, ctx: &egui::Context, c: Command) {
        // While a script runs (on its own thread, on a copy of the document) other
        // commands wait.
        #[cfg(not(target_arch = "wasm32"))]
        if self.job.is_some() && c != Command::Quit {
            self.status = "Waiting for the command to finish.".into();
            return;
        }
        // What writes or plays the movie needs the fonts, still being read just after the start.
        if matches!(
            c,
            Command::Publish
                | Command::Export(_)
                | Command::TestMovie
                | Command::TestScene
                | Command::ExportSymbolSwf(_)
                | Command::ExportSymbolSwc(_)
                | Command::ConvertToCompiledClip(_)
                | Command::CopyFontName
        ) {
            self.wait_for_fonts();
        }
        match c {
            Command::LibraryIn(g, a) => {
                if let Some(o) = self
                    .others
                    .iter_mut()
                    .find(|o| !o.stale && window_group(o) == g)
                {
                    if let Err(e) = o.library_action(a) {
                        self.status = e;
                    }
                    self.invalidate_libraries();
                }
                return;
            }
            Command::ToDocument(g) => {
                if let Some(i) = (0..self.doc_count())
                    .find(|&i| self.doc_at(i).is_some_and(|o| window_group(o) == g))
                {
                    self.switch_document(i);
                }
                return;
            }
            Command::Video(v) => {
                self.video_command(ctx, v);
                return;
            }
            Command::NewLibraryPanel => {
                // Panels closed since are forgotten; the new one shows what this one did.
                let open: Vec<u32> = self.dock.as_ref().map_or(Vec::new(), |d| {
                    d.iter_all_tabs()
                        .filter_map(|(_, t)| match t {
                            dock::Pane::Library(n) => Some(*n),
                            _ => None,
                        })
                        .collect()
                });
                self.extra_libraries.retain(|n, _| open.contains(n));
                let n = (1..).find(|n| !open.contains(n)).unwrap_or(1);
                // Unpinned, on the document the dock's panel shows.
                let st = &self.library_state;
                let new = LibState {
                    chosen: Some(st.shown),
                    pinned: None,
                    ..st.clone()
                };
                self.extra_libraries.insert(n, (Default::default(), new));
                self.show_pane(ctx, dock::Pane::Library(n));
                return;
            }
            _ => {}
        }
        // A menu command or another tool ends text editing first (as one History step); these leave
        // it going, as legacy 5.5 does (F5, zoom, Undo, Document Settings).
        let keeps_editing = matches!(
            c,
            Command::Tool(session::Tool::Text)
                | Command::TextOp(_)
                | Command::Undo
                | Command::Redo
                | Command::ZoomIn
                | Command::ZoomOut
                | Command::Zoom(_)
                | Command::Magnify(_)
                | Command::Preview(_)
                | Command::TogglePasteboard
                | Command::ToggleHideEdges
                | Command::ToggleTabOrder
                | Command::ToggleView(_)
                | Command::Save
                | Command::SaveAs
                | Command::SaveAll
                | Command::DocumentSettings
                | Command::TestMovie
                | Command::TestScene
                | Command::Frames(_)
                | Command::ToggleScrollable
                | Command::CheckSpelling
                | Command::ShowPanel(_)
                | Command::TogglePanel(_)
                | Command::Panel(_)
                | Command::HidePanels
                | Command::ShowBottom(_)
                | Command::ToggleTools
                | Command::ToggleEditBar
                | Command::ToggleController
                | Command::Help
        );
        if let Some(s) = &mut self.session
            && s.text_edit.is_some()
            && !keeps_editing
        {
            s.text_end();
            self.stage.invalidate();
        }
        if let Command::Open = c {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.open = Some(OpenDialog::at(self.dialog_dir()));
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.status = "Drop a .fla file on the window to open it.".into();
            }
            return;
        }
        if let Command::SwatchMenu(op) = c {
            self.swatch_menu(op);
            return;
        }
        if let Command::ManageCommands = c {
            self.manage_commands = Some(ManageCommands::default());
            return;
        }
        match &c {
            Command::FontEmbedding(name, add) => {
                if let Some(s) = &self.session {
                    let mut d = font_embed::FontEmbedDialog::new(s, name.as_deref());
                    if *add {
                        d.add(s);
                    }
                    self.font_embed = Some(d);
                }
                return;
            }
            Command::CheckSpelling => {
                // Legacy 5.5 asks for Setup first, the first time.
                if !self.spelling.configured {
                    self.spell_setup = Some(spelling::SetupDialog::new(&self.spelling));
                } else if let Some(s) = &mut self.session {
                    self.spell_check = Some(spelling::CheckDialog::new(s, &mut self.spelling));
                }
                return;
            }
            Command::SpellingSetup => {
                self.spell_setup = Some(spelling::SetupDialog::new(&self.spelling));
                return;
            }
            Command::FindAndReplace => {
                self.find.open = true;
                return;
            }
            Command::FindNext => {
                // Without a search set up yet, the panel instead.
                match &mut self.session {
                    Some(s) if self.find.ready() => {
                        self.find.find_next(s);
                        self.stage.invalidate();
                    }
                    _ => self.find.open = true,
                }
                return;
            }
            _ => {}
        }
        if let Command::PickScript = c {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let dir = commands_dir()
                    .filter(|d| d.is_dir())
                    .or_else(|| std::env::current_dir().ok())
                    .unwrap_or_default();
                self.open = Some(OpenDialog {
                    script: true,
                    ..OpenDialog::at(dir)
                });
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.status = "Drop a .jsfl file on the window to run it.".into();
            }
            return;
        }
        if let Command::ReplayScript(label, script) = c {
            if let Some(id) = self.session.as_ref().map(|s| s.id) {
                self.run_steps(id, label, "Replay Steps", &script);
            }
            return;
        }
        if let Command::ReplaySteps = c {
            let Some(s) = &self.session else { return };
            self.history_sel.follow(s);
            let (script, missing) = jsfl::script(&self.history_sel.pick(s.history.done()));
            if missing > 0 {
                self.status = format!("{missing} step(s) without JSFL can't be replayed");
            }
            // Several are one step (legacy 5.5); one replayed keeps its name.
            let label = match &self.history_sel.pick(s.history.done())[..] {
                [one] => one.label.clone(),
                _ => "Replay Steps".into(),
            };
            let id = s.id;
            self.run_steps(id, label, "Replay Steps", &script);
            return;
        }
        // Steps copied in the History panel, still the last thing copied: run as one step.
        if let Command::Paste(center) = c
            && let (Some(steps), Some(s)) = (&self.copied_steps, &self.session)
            && let Some(session::OutsideClip::Text(t)) =
                outside_clip(ctx, self.system_clip, self.clip_image_out)
            && t.lines().eq(steps.lines())
        {
            if center {
                let id = s.id;
                self.run_steps(id, "Paste".into(), "Paste", &t);
            }
            return;
        }
        if let Command::ClearHistory = c {
            if let Some(s) = &mut self.session {
                s.history.clear();
                self.history_sel = StepSelection::default();
                self.status = "History cleared".into();
            }
            return;
        }
        if matches!(c, Command::CopySteps | Command::SaveSteps(_)) {
            let Some(s) = &self.session else { return };
            self.history_sel.follow(s);
            let (script, missing) = jsfl::script(&self.history_sel.pick(s.history.done()));
            let skipped = if missing > 0 {
                format!(" ({missing} step(s) without JSFL left out)")
            } else {
                String::new()
            };
            match &c {
                Command::SaveSteps(name) => match save_command(name, &script) {
                    Ok(p) => self.status = format!("Saved {}{skipped}", p.display()),
                    Err(e) => self.status = e,
                },
                _ => {
                    self.copied_steps = Some(script.clone());
                    ctx.copy_text(script);
                    self.status = format!("Copied the steps as JSFL{skipped}");
                }
            }
            return;
        }
        if let Command::CopyMotionAs3 = &c {
            let Some(s) = self.session.as_ref() else {
                return;
            };
            let sel = s.frame_selection();
            let tl = s.current().timeline.clone();
            match ide_command::motion::span_at(&s.doc, &tl, sel.layers.0, sel.frames.0)
                .ok_or_else(|| "Select frames of a motion tween to copy its motion.".to_owned())
                .and_then(|(fp, _)| {
                    ide_command::motion_as3::code(&s.doc, &fp).map_err(|e| e.to_string())
                }) {
                Ok(code) => {
                    ctx.copy_text(code);
                    self.status = "Copied the motion as ActionScript 3.0".into();
                }
                Err(e) => self.status = e,
            }
            return;
        }
        // Legacy 5.5 doesn't grey these without a document.
        if matches!(
            c,
            Command::CopyFontName | Command::CopyMotionXml | Command::MotionXmlFile(_)
        ) && self.session.is_none()
        {
            self.status = "Open a document first.".into();
            return;
        }
        if let Command::CopyFontName = &c {
            if let Some(s) = self.session.as_ref() {
                let (_, attrs) = properties::text_state(s);
                let name = ide_publish::script_font(s.renderer.fonts().map(|f| &**f), &attrs);
                self.status = format!("Copied the font name \"{name}\"");
                ctx.copy_text(name);
            }
            return;
        }
        if let Command::CopyMotionXml | Command::MotionXmlFile(true) = &c {
            let Some(s) = self.session.as_ref() else {
                return;
            };
            match s.motion_xml() {
                Ok(text) if c == Command::CopyMotionXml => {
                    ctx.copy_text(text);
                    self.status = "Copied the motion as XML".into();
                }
                #[cfg(not(target_arch = "wasm32"))]
                Ok(text) => {
                    self.save_text = Some(text);
                    self.open = Some(OpenDialog {
                        motion_xml: Some(true),
                        save: Some("untitled".into()),
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
                #[cfg(target_arch = "wasm32")]
                Ok(_) => {
                    self.status = "Exporting needs the desktop app; use Copy Motion as XML.".into()
                }
                Err(e) => self.status = e,
            }
            return;
        }
        if let Command::MotionXmlFile(false) = &c {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.open = Some(OpenDialog {
                    motion_xml: Some(false),
                    ..OpenDialog::at(self.dialog_dir())
                });
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.status = "Importing a motion needs the desktop app.".into();
            }
            return;
        }
        if let Command::RunScript(path) = &c {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            match std::fs::read(path) {
                Ok(b) => {
                    self.script_path = Some(path.clone());
                    self.run_script(&name, &String::from_utf8_lossy(&b));
                }
                Err(e) => self.status = format!("{}: {e}", path.display()),
            }
            return;
        }
        if let Command::Import(to_stage) = c {
            self.replace_sound = None;
            self.bitmap_fill_import = None;
            self.open_import_dialog(to_stage);
            return;
        }
        if matches!(c, Command::ImportWasm) {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.open = Some(OpenDialog {
                    import: Some(false),
                    wasm: true,
                    ..OpenDialog::at(self.dialog_dir())
                });
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.status = wasm_import::NOT_IN_BROWSER.into();
            }
            return;
        }
        if matches!(c, Command::ImportVideo) {
            // Legacy 5.5's wizard opens first, its video picked with Browse… or given as a URL.
            if let Some(s) = &self.session {
                self.video_import = Some(VideoImport::new(
                    String::new(),
                    Vec::new(),
                    ide_publish::Settings::of(&s.doc).as_version >= 3,
                ));
            }
            return;
        }
        match &c {
            Command::NewDialog => {
                self.new_doc = Some(new_document::NewDocDialog::new());
                return;
            }
            Command::CloseAll => {
                if self.session.is_some() {
                    self.closing_all = Some(false);
                    self.run(ctx, Command::Close);
                }
                return;
            }
            Command::SaveAll => {
                self.save_all(ctx);
                return;
            }
            Command::SwitchDocument(i) => {
                self.switch_document(*i);
                return;
            }
            Command::CloseDocument(i) => {
                self.switch_document(*i);
                self.run(ctx, Command::Close);
                return;
            }
            Command::NextDocument(back) => {
                let n = self.doc_count();
                if n > 1 {
                    let i = if *back {
                        (self.active_at + n - 1) % n
                    } else {
                        (self.active_at + 1) % n
                    };
                    self.switch_document(i);
                }
                return;
            }
            Command::SaveAsTemplate => {
                if let Some(s) = &self.session {
                    self.save_template = Some(save_template::SaveTemplate::new(
                        s.doc.clone(),
                        new_document::templates_dir().as_deref(),
                    ));
                }
                return;
            }
            Command::Revert => {
                match &self.session {
                    Some(s) if s.file.is_some() && s.dirty => self.revert_prompt = true,
                    Some(_) => {
                        self.status =
                            "Revert needs a saved document with changes since it was saved.".into();
                    }
                    None => {}
                }
                return;
            }
            Command::PublishPreview(p) => {
                self.publish_preview(ctx, *p);
                return;
            }
            Command::New => {
                self.untitled += 1;
                let name = format!("Untitled-{}.fla", self.untitled);
                let mut doc = ide_model::Document::new_blank(&name);
                if prefs::behavior().named_anchor {
                    ide_command::scene::anchor_scenes(&mut doc);
                }
                self.prefs.view_defaults.apply(&mut doc);
                self.set_document(name, doc);
                return;
            }
            Command::Publish => {
                self.publish(ctx);
                return;
            }
            Command::ExportSelection => {
                // The legacy tool writes FXG only here.
                self.status =
                    "Export Selection writes FXG, which SplashCraft doesn't support.".into();
                return;
            }
            Command::Export(kind) => {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(s) = &self.session {
                    let k = usize::from(*kind == export_ui::Kind::Movie);
                    let format = export_ui::formats(*kind)[self.export_format[k]];
                    let stem = s.stem().to_owned();
                    let dir = s
                        .file
                        .as_ref()
                        .and_then(|f| f.parent().map(std::path::Path::to_path_buf))
                        .or_else(|| std::env::current_dir().ok())
                        .unwrap_or_default();
                    self.open = Some(OpenDialog {
                        save: Some(format!("{stem}.{}", format.1)),
                        export: Some((*kind, self.export_format[k])),
                        ..OpenDialog::at(dir)
                    });
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = kind;
                    self.status = "Exporting from the browser is not available yet.".into();
                }
                return;
            }
            Command::TestMovie => {
                self.test_movie(ctx);
                return;
            }
            Command::TestScene => {
                self.test_scene(ctx);
                return;
            }
            Command::ClearPublishCache(test) => {
                // Legacy 5.5 clears its compiled-class cache; SplashCraft keeps none.
                self.status = "The publish cache is empty.".into();
                if *test {
                    self.test_movie(ctx);
                }
                return;
            }
            Command::PlayOption(k) => {
                let p = &mut self.play;
                match k {
                    0 => p.looping = !p.looping,
                    1 => p.all_scenes = !p.all_scenes,
                    2 => p.frame_actions = !p.frame_actions,
                    // No sound plays on the stage or in Test Movie yet: only the setting.
                    _ => self.mute_sounds = !self.mute_sounds,
                }
                return;
            }
            Command::WarningOn(i) => {
                if !self.prefs.behavior.warns(*i) {
                    self.prefs.behavior.set_warns(*i, true);
                    apply_behavior(ctx, self.prefs.behavior);
                    if self.persist
                        && let Err(e) = self.prefs.save()
                    {
                        self.status = format!("Preferences not saved: {e}");
                    }
                }
                return;
            }
            Command::PublishSettings => {
                if let Some(s) = &self.session {
                    let stem = s.stem().to_owned();
                    self.publish_settings =
                        Some(publish_settings::PublishSettingsDialog::new(&s.doc, &stem));
                }
                return;
            }
            Command::ScriptSettings => {
                if let Some(s) = &self.session {
                    let stem = s.stem().to_owned();
                    self.publish_settings = Some(
                        publish_settings::PublishSettingsDialog::script_settings(&s.doc, &stem),
                    );
                }
                return;
            }
            Command::EditDocumentClass => {
                self.edit_document_class();
                return;
            }
            Command::SetDocumentClass(class) => {
                self.set_document_class(class.clone());
                return;
            }
            Command::ContentPathFile => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let dir = self
                        .session
                        .as_ref()
                        .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf))
                        .filter(|d| !d.as_os_str().is_empty())
                        .or_else(|| std::env::current_dir().ok())
                        .unwrap_or_default();
                    self.open = Some(OpenDialog {
                        content_path: true,
                        ..OpenDialog::at(dir)
                    });
                }
                return;
            }
            Command::CuePointsFile(text) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let dir = self
                        .session
                        .as_ref()
                        .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf))
                        .filter(|d| !d.as_os_str().is_empty())
                        .or_else(|| std::env::current_dir().ok())
                        .unwrap_or_default();
                    let export = text.is_some();
                    self.save_text = text.clone();
                    self.open = Some(OpenDialog {
                        cue_points: Some(export),
                        save: export.then(String::new),
                        ..OpenDialog::at(dir)
                    });
                }
                #[cfg(target_arch = "wasm32")]
                let _ = text;
                return;
            }
            Command::SwfLog => {
                if let Some(s) = &self.session {
                    let list = ide_command::swf_history::entries(&s.doc);
                    self.output
                        .text
                        .push_str(&ide_command::swf_history::log_text(&list, local_when));
                    self.bottom_tab = 1;
                    self.panels_hidden = false;
                    self.show_pane(ctx, dock::Pane::Output);
                }
                return;
            }
            Command::Save | Command::SaveAs => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let Some(s) = &self.session else { return };
                    match (&c, s.file.clone()) {
                        (Command::Save, Some(path)) => {
                            self.save_to(&path, false);
                        }
                        _ => self.ask_save_as(),
                    }
                }
                #[cfg(target_arch = "wasm32")]
                {
                    self.status = "Saving from the browser is not available yet.".into();
                }
                return;
            }
            Command::OptimizeDialog => {
                // Strength 0 and Preview ticked at each opening.
                self.shape_dialog = Some(match self.last_optimize {
                    ide_command::ShapeOp::Optimize { multiple, .. } => {
                        ide_command::ShapeOp::Optimize {
                            strength: 0.0,
                            multiple,
                        }
                    }
                    op => op,
                });
                self.optimize_preview_on = true;
                self.optimize_preview = None;
                return;
            }
            // Ticks and angles as last used, the strength back at 0.
            Command::AdvancedSmoothDialog => {
                self.optimize_preview = None;
                self.adv_preview_on = true;
                self.adv_dialog = Some((false, 0.0));
                return;
            }
            Command::AdvancedStraightenDialog => {
                self.optimize_preview = None;
                self.adv_preview_on = true;
                self.adv_dialog = Some((true, 0.0));
                return;
            }
            Command::DuplicateWindow => {
                self.duplicate_window();
                return;
            }
            Command::GoTo(g) => {
                if let Some(s) = &mut self.session {
                    let n = s.scene_names().len();
                    let cur = s.current_scene();
                    let to = match *g {
                        GoTo::First => 0,
                        GoTo::Previous => cur.saturating_sub(1),
                        GoTo::Next => (cur + 1).min(n.saturating_sub(1)),
                        GoTo::Last => n.saturating_sub(1),
                        GoTo::Scene(i) => i.min(n.saturating_sub(1)),
                    };
                    if to != cur || s.path.len() > 1 {
                        s.go_to_scene(to);
                    }
                    self.stage.invalidate();
                }
                return;
            }
            Command::TogglePasteboard | Command::ToggleHideEdges | Command::ToggleTabOrder => {
                if let Some(s) = &mut self.session {
                    match c {
                        Command::TogglePasteboard => {
                            s.pasteboard = !s.pasteboard;
                            s.recentre = true;
                        }
                        Command::ToggleHideEdges => s.hide_edges = !s.hide_edges,
                        _ => s.show_tab_order = !s.show_tab_order,
                    }
                    self.stage.invalidate();
                }
                return;
            }
            // Inside a symbol: back to the scene (Edit Document); else the selected instance's
            // symbol, its contents selected, or with nothing selected the Library's selected item.
            Command::EditSymbols => {
                if let Some(s) = &mut self.session {
                    if s.path.len() > 1 {
                        s.exit_to(0);
                    } else if let Some(name) =
                        s.selected_symbol().filter(|_| s.selection.len() == 1)
                    {
                        s.edit_symbol(&name);
                        s.select_all();
                    } else if let Some(name) = s
                        .selected_item
                        .clone()
                        .filter(|n| s.renderer.symbol(n).and_then(|x| x.timeline()).is_some())
                    {
                        s.edit_symbol(&name);
                    } else {
                        self.status =
                            "Select a symbol instance or a Library symbol to edit.".into();
                    }
                    self.stage.invalidate();
                }
                return;
            }
            Command::AddShapeHint
            | Command::RemoveAllHints
            | Command::RemoveShapeHint(_)
            | Command::ToggleShapeHints => {
                if let Some(s) = &mut self.session {
                    let r = match c {
                        Command::AddShapeHint => s.add_shape_hint(),
                        Command::RemoveAllHints => s.remove_all_hints(),
                        Command::RemoveShapeHint(k) => s.remove_shape_hint(k),
                        _ => {
                            s.show_hints = !s.show_hints;
                            Ok(())
                        }
                    };
                    if let Err(e) = r {
                        self.status = e;
                    }
                    self.stage.invalidate();
                }
                return;
            }
            Command::ShapeDialog(soften) => {
                self.shape_dialog = Some(if *soften {
                    self.last_soften
                } else {
                    self.last_expand
                });
                return;
            }
            Command::ConvertToSymbol => {
                if let Some(s) = &self.session {
                    if s.selection.is_empty() && s.parts.is_empty() {
                        self.status = "Select something to convert to a symbol.".into();
                    } else {
                        self.convert_dialog = Some(ConvertDialog::new(
                            s,
                            self.last_convert.0,
                            self.last_convert.1,
                            false,
                        ));
                    }
                }
                return;
            }
            Command::TogglePanel(t) => {
                // A checked Window item hides its panel, as in legacy 5.5.
                let Some(title) = PANEL_TABS.get(*t).map(|p| p.0) else {
                    return;
                };
                let p = dock::Pane::Panel(title.into());
                if self.pane_showing(&p) {
                    if let Some(d) = &mut self.dock {
                        dock::close(d, &p);
                    }
                    self.flyout = None;
                } else {
                    self.right_tab = *t;
                    self.panels_hidden = false;
                    self.show_pane(ctx, p);
                }
                return;
            }
            Command::ShowSwfPanel(file) => {
                self.panels_hidden = false;
                self.show_pane(ctx, dock::Pane::Swf(file.clone()));
                return;
            }
            Command::ShowPanel(t) => {
                self.right_tab = *t;
                self.panels_hidden = false;
                if let Some(title) = PANEL_TABS.get(*t).map(|p| p.0) {
                    self.show_pane(ctx, dock::Pane::Panel(title.into()));
                }
                return;
            }
            Command::ShowBottom(t) => {
                let pane = match t {
                    0 => dock::Pane::Timeline,
                    1 => dock::Pane::Output,
                    2 => dock::Pane::CompilerErrors,
                    _ => dock::Pane::MotionEditor,
                };
                // Ticked: chosen again it is hidden, as the other panels.
                if self.pane_showing(&pane) {
                    if let Some(d) = &mut self.dock {
                        dock::close(d, &pane);
                    }
                    self.flyout = None;
                    return;
                }
                self.bottom_tab = *t;
                self.panels_hidden = false;
                self.show_pane(ctx, pane);
                return;
            }
            Command::Workspace(name) => {
                self.set_workspace(ctx, name, false);
                return;
            }
            Command::ResetWorkspace => {
                let name = self.workspace.clone();
                self.set_workspace(ctx, &name, true);
                return;
            }
            Command::NewWorkspace => {
                self.new_workspace = Some(String::new());
                return;
            }
            Command::ManageWorkspaces => {
                self.manage_ws = Some(ManageWs::default());
                return;
            }
            Command::PanelFocus(forward) => {
                if let Some(d) = &mut self.dock {
                    dock::panel_focus(d, *forward);
                }
                return;
            }
            Command::HidePanels => {
                self.panels_hidden = !self.panels_hidden;
                return;
            }
            Command::ToggleController => {
                self.controller = !self.controller;
                return;
            }
            Command::ToggleEditBar => {
                self.edit_bar_shown = !self.edit_bar_shown;
                return;
            }
            Command::Preset(act) => {
                let Some(s) = self.session.as_mut() else {
                    return;
                };
                let r = match act {
                    motion_presets::PresetAct::Apply(p) => p
                        .read()
                        .and_then(|x| s.apply_motion_preset(&x, &p.jsfl_path(), false)),
                    motion_presets::PresetAct::ApplyAtEnd(p) => p
                        .read()
                        .and_then(|x| s.apply_motion_preset(&x, &p.jsfl_path(), true)),
                    motion_presets::PresetAct::Import(folder) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            self.open = Some(OpenDialog {
                                preset: Some(file_dialog::PresetFile::Import(folder.clone())),
                                ..OpenDialog::at(self.dialog_dir())
                            });
                        }
                        let _ = folder;
                        Ok(())
                    }
                    motion_presets::PresetAct::Export(p) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            self.open = Some(OpenDialog {
                                save: Some(format!("{}.xml", p.name)),
                                preset: Some(file_dialog::PresetFile::Export(p.path.clone())),
                                ..OpenDialog::at(self.dialog_dir())
                            });
                        }
                        let _ = p;
                        Ok(())
                    }
                    motion_presets::PresetAct::Save(name) => match s.selected_motion() {
                        Some(m) => motion_presets::save(name, &m).map(|_| {
                            self.presets.reload();
                        }),
                        None => {
                            Err("Select an instance in a motion tween to save its motion.".into())
                        }
                    },
                };
                if let Err(e) = r {
                    self.presets.note(e.clone());
                    self.status = e;
                }
                return;
            }
            Command::AddSnippet(sn) => {
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| extlib::as_version(&s.doc) < 3)
                {
                    self.status = "Code snippets need an ActionScript 3.0 document.".into();
                    return;
                }
                let script = snippets::script(sn);
                self.run_script(&sn.title, &script);
                // As in legacy 5.5, the Actions panel shows the frame's code.
                if !self.pane_showing(&dock::Pane::Panel("ACTIONS".into())) {
                    self.show_pane(ctx, dock::Pane::Panel("ACTIONS".into()));
                }
                return;
            }
            Command::Snippets(a) => {
                match a {
                    snippets::SnippetAct::Add(sn) => {
                        self.status = format!("Add {}", sn.title);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    snippets::SnippetAct::Edit(p) => {
                        let p = p.clone();
                        self.open_script(ctx, &p);
                    }
                    snippets::SnippetAct::Help => {
                        let at = help::panel_section("Code Snippets");
                        self.help.open_at(at.as_deref());
                    }
                    // Legacy 5.5's file dialogs.
                    #[cfg(not(target_arch = "wasm32"))]
                    snippets::SnippetAct::Import => {
                        self.open = Some(OpenDialog {
                            snippets_xml: Some(false),
                            ..OpenDialog::at(self.dialog_dir())
                        });
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    snippets::SnippetAct::Export(_) => {
                        self.open = Some(OpenDialog {
                            save: Some("untitled".into()),
                            snippets_xml: Some(true),
                            ..OpenDialog::at(self.dialog_dir())
                        });
                    }
                    #[cfg(target_arch = "wasm32")]
                    _ => {}
                }
                return;
            }
            Command::OpenExternalLibrary => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.open = Some(OpenDialog {
                        external: true,
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
                return;
            }
            Command::OpenRecent(p) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let p = p.clone();
                    self.open_path(&p);
                }
                #[cfg(target_arch = "wasm32")]
                let _ = p;
                return;
            }
            Command::OpenLibraryFile(p) => {
                self.open_external(p);
                return;
            }
            Command::SaveOutput => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.save_text = None;
                    self.open = Some(OpenDialog {
                        save: Some("Output.txt".into()),
                        text: true,
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
                return;
            }
            Command::CompilerErrors(output::ErrorsAct::GoTo(source, line)) => {
                self.go_to_source(ctx, source, *line);
                return;
            }
            Command::ToggleTools => {
                self.tools_hidden = !self.tools_hidden;
                if let Some(d) = &mut self.dock {
                    if self.tools_hidden {
                        dock::close(d, &dock::Pane::Tools);
                    } else if matches!(dock::find(d, &dock::Pane::Tools), dock::Found::None) {
                        // Back at the window's right edge, as in Essentials.
                        let tree = d.main_surface_mut();
                        let [_, new] = tree.split_right(
                            egui_dock::NodeIndex::root(),
                            0.97,
                            vec![dock::Pane::Tools],
                        );
                        if let Ok(leaf) = tree.leaf_mut(new) {
                            leaf.tab_bar_hidden = true;
                        }
                    }
                }
                return;
            }
            Command::ComponentDefinition(n) => {
                if let Some(s) = &self.session
                    && let Some(def) = ide_command::component::definition(&s.doc, n)
                {
                    let set = ide_publish::Settings::of(&s.doc);
                    let versions = (u32::from(set.version), set.as_version);
                    self.component_def = Some(library_tools::ComponentDialog::new(
                        n.clone(),
                        def,
                        versions,
                    ));
                }
                return;
            }
            Command::About => {
                self.about.open = true;
                return;
            }
            Command::Preferences => {
                self.prefs_dialog =
                    Some(prefs::PrefsDialog::new(&self.prefs).with_fonts(self.fonts.clone()));
                return;
            }
            Command::KeyboardShortcuts => {
                self.shortcuts_dialog = Some(shortcuts::Dialog::new());
                return;
            }
            Command::CustomizeTools => {
                self.tools_dialog = Some(tools_custom::Dialog::new(self.tool_layout.clone()));
                return;
            }
            Command::FontMapping => {
                match &self.session {
                    Some(s) => {
                        self.font_mapping_dialog = Some(font_mapping::Dialog::new(
                            &s.name,
                            &s.doc,
                            self.fonts.as_deref(),
                            self.font_mapping.clone(),
                        ));
                    }
                    None => self.status = "Font Mapping: no document open.".into(),
                }
                return;
            }
            Command::Help => {
                self.help.open_at(None);
                return;
            }
            Command::LibraryPaste(src, names) => {
                // As legacy 5.5 pastes library items: into the library only (pasting into the same
                // document changes nothing); an item the library has with other contents is asked
                // about.
                if let Some(s) = &mut self.session {
                    if !ide_command::library::import_conflicts(&s.doc, &src.0, names).is_empty() {
                        self.lib_conflict = Some(extlib::ConflictAsk {
                            src: (*src.0).clone(),
                            names: names.clone(),
                            stage: None,
                            paste: None,
                            how: Default::default(),
                            timeline: None,
                        });
                        return;
                    }
                    let r = match ide_command::library::import(&s.doc, &src.0, names) {
                        Ok((c, _)) => s.edit("Paste", c),
                        // Everything is here already.
                        Err(ide_command::Error::NoSymbol) => Ok(()),
                        Err(e) => Err(e.to_string()),
                    };
                    if let Err(e) = r {
                        self.status = e;
                    }
                    self.library.invalidate();
                }
                return;
            }
            Command::BitmapProperties(n) => {
                if let Some(s) = &mut self.session {
                    let px = s.renderer.bitmap_pixels(n);
                    self.bitmap_props = library_tools::BitmapDialog::new(&s.doc, n, px);
                }
                return;
            }
            Command::VideoProperties(n) => {
                if let Some(s) = &self.session {
                    self.video_props = library_tools::VideoDialog::new(&s.doc, n);
                }
                return;
            }
            Command::LibraryDuplicate(n) => {
                if let Some(s) = &self.session {
                    self.convert_dialog = ConvertDialog::duplicate(s, n);
                }
                return;
            }
            Command::LibraryMoveTo(names) => {
                if let Some(s) = &self.session {
                    let m = MoveToFolder::new(self.move_to_choice, &library_folders(&s.doc));
                    self.move_items = Some((names.clone(), m));
                }
                return;
            }
            Command::LibraryMoveAsk(folder, names) => {
                self.move_ask = Some((folder.clone(), names.clone(), Default::default()));
                return;
            }
            Command::UpdateMedia(names) => {
                if let Some(s) = &self.session {
                    self.update_dialog = Some(UpdateDialog::media(s, names));
                }
                return;
            }
            Command::UpdateSymbols(names) => {
                if let Some(s) = &self.session {
                    self.update_dialog = Some(UpdateDialog::new(s, names));
                }
                return;
            }
            Command::ClipProperties(n) => {
                if let Some(s) = &self.session {
                    self.clip_props = library_tools::ClipDialog::new(&s.doc, n);
                }
                return;
            }
            Command::SharedLibraryUrl => {
                self.rsl_url = self
                    .session
                    .as_ref()
                    .map(|s| s.doc.dom.shared_library_url.clone().unwrap_or_default());
                return;
            }
            Command::EditWith(n) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.open = Some(OpenDialog {
                        library: Some(file_dialog::LibraryFile::EditWith(n.clone())),
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
                #[cfg(target_arch = "wasm32")]
                let _ = n;
                return;
            }
            Command::EditSource(n) => {
                #[cfg(not(target_arch = "wasm32"))]
                if let Err(e) = self.edit_source(n.clone(), None) {
                    self.status = format!("{n}: {e}");
                }
                #[cfg(target_arch = "wasm32")]
                let _ = n;
                return;
            }
            Command::EditClass(n) => {
                self.edit_class(n);
                return;
            }
            Command::ExportSymbolSwc(n) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let leaf = n.rsplit('/').next().unwrap_or(n).to_owned();
                    self.open = Some(OpenDialog {
                        save: Some(format!("{leaf}.swc")),
                        library: Some(file_dialog::LibraryFile::ExportSwc(n.clone())),
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
                #[cfg(target_arch = "wasm32")]
                let _ = n;
                return;
            }
            Command::ConvertToCompiledClip(n) => {
                let n = n.clone();
                if let Err(e) = self.convert_to_compiled_clip(&n) {
                    self.status = format!("{n}: {e}");
                }
                return;
            }
            Command::ExportSymbolSwf(n) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let leaf = n.rsplit('/').next().unwrap_or(n).to_owned();
                    self.open = Some(OpenDialog {
                        save: Some(format!("{leaf}.swf")),
                        library: Some(file_dialog::LibraryFile::ExportSwf(n.clone())),
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
                #[cfg(target_arch = "wasm32")]
                let _ = n;
                return;
            }
            Command::SaveSpanPreset => {
                match self.session.as_ref().and_then(|s| s.span_motion()) {
                    Some(m) => self.save_preset = Some((String::new(), m)),
                    None => self.status = "Select frames of a motion tween.".into(),
                }
                return;
            }
            Command::LayerProperties => {
                if let Some(s) = &mut self.session {
                    s.open_layer_props = Some(s.selected_layer.unwrap_or(0));
                }
                return;
            }
            Command::NewVideo => {
                if let Some(s) = &self.session {
                    let name = (1..)
                        .map(|n| format!("Video {n}"))
                        .find(|n| !ide_command::symbol::name_taken(&s.doc, n))
                        .unwrap_or_default();
                    self.video_dialog = Some(name);
                }
                return;
            }
            Command::NewSymbol => {
                if let Some(s) = &self.session {
                    self.convert_dialog = Some(ConvertDialog::new(
                        s,
                        self.last_convert.0,
                        self.last_convert.1,
                        true,
                    ));
                }
                return;
            }
            Command::SymbolProperties(name)
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| sound::item(&s.doc, name).is_some()) =>
            {
                if let Some(s) = &self.session {
                    self.sound_props = sound::SoundPropsDialog::new(&s.doc, name);
                }
                return;
            }
            Command::SymbolProperties(name) => {
                if let Some(s) = &self.session
                    && let Some(f) = s
                        .doc
                        .symbols
                        .values()
                        .find(|f| f.item.name.as_deref() == Some(name.as_str()))
                {
                    let it = &f.item;
                    let kind =
                        ide_command::symbol::Kind::of(it.symbol_type.as_deref().unwrap_or(""));
                    let as3 = extlib::as_version(&s.doc) >= 3;
                    let mut linkage =
                        ide_command::library::symbol_linkage(&s.doc, name).unwrap_or_default();
                    if as3 && linkage.export_for_as && linkage.base_class.is_empty() {
                        linkage.base_class =
                            ide_command::library::default_base_class(kind).to_owned();
                    }
                    let source = ide_command::library::source_link(&s.doc, name);
                    self.props_dialog = Some(PropsDialog {
                        short: name.rsplit('/').next().unwrap_or(name).to_owned(),
                        name: name.clone(),
                        kind,
                        linkage,
                        as3,
                        scale9: it.scale_grid_left.is_some(),
                        had_scale9: it.scale_grid_left.is_some(),
                        warn_clip: None,
                        warn_dont: false,
                        source,
                        source_doc: None,
                        pick: None,
                        edit: false,
                    });
                }
                return;
            }
            Command::EditGrid => {
                if let Some(s) = &self.session {
                    self.grid_dialog = Some(ide_command::ViewSettings::of(&s.doc));
                    self.grid_over = self.prefs.behavior.grid_over;
                }
                return;
            }
            Command::EditGuides | Command::EditSnapping => {
                if let Some(s) = &self.session {
                    let v = ide_command::ViewSettings::of(&s.doc);
                    self.view_dialog = Some((matches!(c, Command::EditGuides), v));
                }
                return;
            }
            Command::ScaleRotateDialog => {
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| !s.selection.is_empty() || s.selected_path().is_some())
                {
                    self.scale_rotate = Some((100.0, 0.0));
                } else {
                    self.status = "Select the elements to scale and rotate.".into();
                }
                return;
            }
            Command::DuplicateSymbol => {
                if let Some(s) = &self.session {
                    match s.selected_symbol() {
                        Some(name) => {
                            self.duplicate_symbol =
                                Some(ide_command::library::copy_name(&s.doc, &name));
                        }
                        None => self.status = "Select an instance to duplicate its symbol.".into(),
                    }
                }
                return;
            }
            Command::EditInNewWindow(name) => {
                self.edit_in_new_window(name.clone());
                return;
            }
            Command::CentrePoint3D(set) => {
                if let Some(s) = &mut self.session
                    && let Err(e) = s.centre_point_3d(*set)
                {
                    self.status = e;
                }
                return;
            }
            Command::TraceBitmap => {
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.selected_bitmap().is_some())
                {
                    self.trace_dialog = Some(self.last_trace);
                } else {
                    self.status = "Select a bitmap to trace.".into();
                }
                return;
            }
            Command::ConvertToBitmap => {
                if let Some(s) = &mut self.session {
                    match s.convert_to_bitmap(session::now()) {
                        Ok(()) => self.stage.invalidate(),
                        Err(e) => self.status = e,
                    }
                }
                return;
            }
            Command::Lock | Command::UnlockAll => {
                if let Some(s) = &mut self.session {
                    let r = if matches!(c, Command::Lock) {
                        s.lock_selection()
                    } else {
                        s.unlock_all()
                    };
                    match r {
                        Ok(()) => self.stage.invalidate(),
                        Err(e) => self.status = e,
                    }
                }
                return;
            }
            Command::AtFrame(layer, frame, inner) => {
                if let Some(s) = &mut self.session {
                    s.selected_layer = Some(*layer);
                    s.frame_sel = Some(session::FrameSel {
                        layers: (*layer, *layer),
                        frames: (*frame, frame + 1),
                    });
                }
                self.run(ctx, (**inner).clone());
                return;
            }
            Command::FindLink(fwd) => {
                if let Some(s) = &mut self.session {
                    s.find_link(*fwd);
                }
                return;
            }
            Command::ToggleScrollable => {
                if let Some(s) = &mut self.session {
                    let on = s.text_is_scrollable();
                    s.text_scrollable(!on);
                    self.stage.invalidate();
                }
                return;
            }
            Command::SwapVideo => {
                if let Some(s) = &self.session
                    && let Some(name) = s.selected_video()
                {
                    self.swap_bitmap = Some(SwapBitmap {
                        current: name.clone(),
                        choice: name,
                        preview: None,
                        video: true,
                    });
                }
                return;
            }
            Command::ShowInLibrary => {
                if self.session.as_mut().is_some_and(|s| s.show_in_library()) {
                    self.right_tab = 1;
                    self.panels_hidden = false;
                    self.show_pane(ctx, dock::Pane::Panel(PANEL_TABS[1].0.into()));
                }
                return;
            }
            Command::SwapBitmap => {
                if let Some(s) = &self.session {
                    match s.selected_bitmap() {
                        Some(name) => {
                            self.swap_bitmap = Some(SwapBitmap {
                                current: name.clone(),
                                choice: name,
                                preview: None,
                                video: false,
                            })
                        }
                        None => self.status = "Select a bitmap to swap.".into(),
                    }
                }
                return;
            }
            Command::SwapSymbol => {
                if let Some(s) = &self.session {
                    match s.selected_symbol() {
                        Some(name) => self.swap_dialog = Some(name),
                        None => self.status = "Select instances of one symbol to swap.".into(),
                    }
                }
                return;
            }
            Command::FileInfo => {
                if let Some(s) = &self.session {
                    let name = if s.file.is_none() { s.stem() } else { &s.name };
                    self.file_info = Some(file_info::FileInfo::new(
                        name.to_owned(),
                        s.file_info(),
                        s.xmp_packet(),
                        s.created.clone(),
                    ));
                }
                return;
            }
            Command::DocumentSettings => {
                if let Some(s) = &mut self.session {
                    let d = ide_command::DocumentSettings::of(&s.doc.dom);
                    let n = new_document::defaults_for(&s.doc);
                    self.doc_extra = DocExtra {
                        size: (d.width, d.height),
                        matched: 0,
                        scale: false,
                        adjust_3d: true,
                        defaults: (n.width, n.height),
                        contents: s.contents_bounds(),
                    };
                    self.doc_settings = Some(d);
                }
                return;
            }
            _ => {}
        }
        if let Command::Quit = c {
            self.request_quit(ctx);
            return;
        }
        if c == Command::Close && self.sibling_windows() > 0 {
            self.close_window(ctx);
            return;
        }
        let Some(s) = &mut self.session else {
            return;
        };
        match c {
            Command::Close => {
                if s.dirty {
                    self.save_prompt = Some(Discard::Close);
                } else {
                    self.discard(ctx, Discard::Close);
                }
            }
            // Twice or half the magnification about the view's centre, within 8% to 2000%, as
            // legacy 5.5.
            Command::ZoomIn | Command::ZoomOut => {
                let z = s.zoom_to.unwrap_or(s.zoom);
                s.zoom_to = Some(if c == Command::ZoomIn {
                    z * 2.0
                } else {
                    z / 2.0
                });
            }
            Command::Zoom(v) => {
                s.zoom = v * s.zoom_per;
                s.recentre = true;
                s.fit_window = false;
            }
            Command::Magnify(m) => {
                s.fit_window = m == Magnify::Window && !s.fit_window;
                s.magnify = match m {
                    Magnify::Window => s.fit_window.then(|| s.frame_rect()),
                    Magnify::Frame => Some(s.frame_rect()),
                    // An empty frame: the stage (not checked against legacy 5.5).
                    Magnify::All => Some(s.content_bounds().unwrap_or_else(|| s.frame_rect())),
                };
                if m != Magnify::Window {
                    s.fit_window = false;
                }
            }
            Command::Preview(m) => s.preview_mode = m,
            Command::TransformMode {
                distort,
                envelope,
                scale,
                rotate,
            } => {
                s.tool = session::Tool::FreeTransform;
                s.distort = distort;
                s.envelope = envelope;
                s.ft_scale = scale;
                s.ft_rotate = rotate;
            }
            Command::Duplicate => {
                if let Err(e) = s.duplicate() {
                    self.status = e;
                }
            }
            Command::Stop => {
                s.playing = false;
                self.stage_audio.stop_all();
            }
            Command::PlayStop => {
                if s.playing {
                    s.playing = false;
                    // Stopped by hand: every sound stops.
                    self.stage_audio.stop_all();
                } else {
                    s.start_playing(self.play);
                }
            }
            Command::Undo => {
                if let Some(l) = s.undo() {
                    self.status = format!("Undo {l}");
                }
            }
            Command::Redo => {
                if let Some(l) = s.redo() {
                    self.status = format!("Redo {l}");
                } else if self.repeat_label().is_some()
                    && let Some((_, _, c)) = self.repeat.clone()
                {
                    // Edit ▸ Repeat (the same item and shortcut).
                    self.run(ctx, c);
                }
            }
            Command::UndoTo(n) => {
                while s.history.done().len() > n {
                    if s.undo().is_none() {
                        break;
                    }
                }
                while s.history.done().len() < n {
                    if s.redo().is_none() {
                        break;
                    }
                }
            }
            // With the Subselection tool and anchors selected, the arrow keys move them.
            Command::Nudge(dx, dy)
                if s.tool == session::Tool::Subselection && !s.subsel_anchors().is_empty() =>
            {
                if let Err(e) = s.move_anchors((dx, dy)) {
                    self.status = e;
                }
            }
            Command::Nudge(dx, dy) => s.nudge(dx, dy),
            Command::MoveBy(dx, dy) => s.move_selection(dx, dy),
            Command::Tool(t) => {
                for (k, (_, a, b)) in SHARED_TOOL_KEYS.iter().enumerate() {
                    if t == *a || t == *b {
                        self.key_tools[k] = t;
                    }
                }
                s.tool = t;
            }
            Command::TabSelect(back) => {
                s.tab_select(back);
                self.stage.invalidate();
            }
            // With the Library's list focused, the Edit menu's Cut, Copy, Paste and Clear act on
            // its items, as its keys do (legacy 5.5).
            Command::Cut | Command::Copy | Command::Paste(_) | Command::Delete
                if library::menu_command(
                    ctx,
                    match c {
                        Command::Cut => library::ListKey::Copy(true),
                        Command::Copy => library::ListKey::Copy(false),
                        Command::Delete => library::ListKey::Delete,
                        _ => library::ListKey::Paste,
                    },
                ) => {}
            Command::Delete
                if s.tool == session::Tool::Subselection && !s.subsel_anchors().is_empty() =>
            {
                if let Err(e) = s.delete_anchors() {
                    self.status = e;
                }
            }
            Command::Delete => {
                if let Err(e) = s.delete_selection() {
                    self.status = e;
                }
            }
            Command::Cut | Command::Copy => match s.copy_selection() {
                Ok(items) if !items.is_empty() => {
                    self.clipboard = items;
                    // Cut, an armature's parts are plain instances.
                    self.clip_armature = (c == Command::Copy)
                        .then(|| s.copied_armature().map(Box::new))
                        .flatten();
                    let group = s.window.map_or(s.id, |(g, _)| g);
                    self.clipboard_doc = Some((group, Arc::new((*s.doc).clone())));
                    self.clipboard_timeline = Some(s.current().timeline.clone());
                    // Something on the system clipboard, so the platform sends the next
                    // Ctrl+V (egui-winit sends a paste only when it holds text).
                    ctx.copy_text(format!("{PRODUCT} selection"));
                    // For other programs, as Preferences ▸ Clipboard says.
                    let cp = self.prefs.clipboard;
                    let bits = [8, 24, 32][usize::from(cp.bitmap_type.min(2))];
                    self.clip_image = s.clipboard_image(cp.dpi, bits);
                    self.clip_image_out = false;
                    self.outside_clip = false;
                    if c == Command::Cut {
                        // The lowest layer cut from becomes current.
                        let low = (s.selection.iter().map(|er| er.layer))
                            .chain(s.parts.iter().map(|(f, _)| f.layer))
                            .max();
                        match s.delete_selection() {
                            Ok(()) => s.selected_layer = low.or(s.selected_layer),
                            Err(e) => self.status = e,
                        }
                    }
                }
                Ok(_) => {}
                Err(e) => self.status = e,
            },
            Command::Paste(center) => {
                // Copied in another program since: that, in the middle only (legacy 5.5 greys Paste
                // in Place).
                let outside = outside_clip(ctx, self.system_clip, self.clip_image_out);
                if outside.is_some() && !center {
                    return;
                }
                let at = if center {
                    self.stage.visible_center
                } else {
                    None
                };
                let at = at.or(if center {
                    Some((
                        s.doc.dom.width.unwrap_or(550.0) / 2.0,
                        s.doc.dom.height.unwrap_or(400.0) / 2.0,
                    ))
                } else {
                    None
                });
                if let (Some(what), Some(at)) = (&outside, at) {
                    let now = crate::session::now();
                    let what = session::PasteWhat::Outside(what.clone(), at, now);
                    if let Err(e) = s.paste_command(what) {
                        self.status = e;
                    }
                    self.library.invalidate();
                    self.stage.invalidate();
                    return;
                }
                // From another document: its library items come too; ones this library has with
                // other contents ask first, as legacy 5.5.
                let group = s.window.map_or(s.id, |(g, _)| g);
                let src = self
                    .clipboard_doc
                    .as_ref()
                    .filter(|(from, _)| *from != group)
                    .map(|(_, d)| d.clone());
                s.paste_home = (src.is_none())
                    .then(|| self.clipboard_timeline.clone())
                    .flatten();
                if let Some(src) = &src
                    && !ide_command::library::import_conflicts(
                        &s.doc,
                        src,
                        &ide_command::library::elements_use(&self.clipboard),
                    )
                    .is_empty()
                {
                    self.lib_conflict = Some(extlib::ConflictAsk {
                        src: (**src).clone(),
                        names: Vec::new(),
                        stage: None,
                        paste: Some((self.clipboard.clone(), at)),
                        how: Default::default(),
                        timeline: None,
                    });
                } else {
                    // Copied here: what was deleted or renamed since comes back, as scripts
                    // have it.
                    let src = src.or_else(|| {
                        let used = ide_command::library::elements_use(&self.clipboard);
                        let (_, d) = self.clipboard_doc.as_ref()?;
                        (!s.gone(used).is_empty()).then(|| d.clone())
                    });
                    let what = session::PasteWhat::Items {
                        items: self.clipboard.clone(),
                        src,
                        center: at,
                        how: Default::default(),
                        armature: self.clip_armature.clone(),
                    };
                    if let Err(e) = s.paste_command(what) {
                        self.status = e;
                    }
                }
            }
            Command::ToggleObjectDrawing => s.object_drawing = !s.object_drawing,
            Command::ToggleGlobal3D => s.three_d_global = !s.three_d_global,
            Command::ConvertLinesToFills => {
                if let Err(e) = s.convert_lines_to_fills() {
                    self.status = e;
                }
            }
            Command::Group => {
                if let Err(e) = s.group_selection() {
                    self.status = e;
                }
            }
            Command::Arrange(op) => {
                if let Err(e) = s.arrange_selection(op) {
                    self.status = e;
                }
            }
            Command::Align(op) => {
                if let Err(e) = s.align_selection(op) {
                    self.status = e;
                }
            }
            Command::AlignToStage => s.align_to_stage = !s.align_to_stage,
            Command::ToggleView(t) => {
                let mut v = ide_command::ViewSettings::of(&s.doc);
                match t {
                    ViewToggle::Rulers => v.rulers = !v.rulers,
                    ViewToggle::ShowGuides => v.guides_visible = !v.guides_visible,
                    ViewToggle::SnapToGuides => v.guides_snap = !v.guides_snap,
                    ViewToggle::ShowGrid => v.grid_visible = !v.grid_visible,
                    ViewToggle::SnapToGrid => v.grid_snap = !v.grid_snap,
                    ViewToggle::SnapToPixels => v.pixel_snap = !v.pixel_snap,
                    ViewToggle::SnapToObjects => v.objects_snap = !v.objects_snap,
                    ViewToggle::LockGuides => v.guides_locked = !v.guides_locked,
                    ViewToggle::SnapAlign => v.snap_align = !v.snap_align,
                }
                s.set_view(v);
                self.stage.invalidate();
            }
            Command::ClearGuides => s.set_guides(Vec::new()),
            Command::DistributeToLayers => {
                if let Err(e) = s.distribute_to_layers() {
                    self.status = e;
                }
            }
            // A frame script stops the tween; an object's own script is warned about.
            Command::Frames(FrameAction::MotionTween) if s.tween_scripts().0 => {
                let p = warnings::Pending::new(
                    prefs::WARN_MOTION_FRAME_SCRIPT,
                    warnings::Then::Nothing,
                );
                self.warn(ctx, p);
            }
            Command::Frames(FrameAction::MotionTween)
                if s.tween_scripts().1
                    && self.warn_skip & (1 << prefs::WARN_MOTION_TARGET_SCRIPT) == 0
                    && prefs::behavior().warns(prefs::WARN_MOTION_TARGET_SCRIPT) =>
            {
                let p = warnings::Pending::new(
                    prefs::WARN_MOTION_TARGET_SCRIPT,
                    warnings::Then::MotionTween,
                );
                self.warn(ctx, p);
            }
            Command::Frames(FrameAction::MotionTween)
                if let Some(multiple) = s.tween_needs_symbol() =>
            {
                // Legacy 5.5 asks before making the selection a symbol to tween.
                let which = if multiple {
                    prefs::WARN_TWEEN_MULTIPLE
                } else {
                    prefs::WARN_TWEEN_CONVERT
                };
                self.warn(
                    ctx,
                    warnings::Pending::new(which, warnings::Then::ConvertAndTween),
                );
            }
            // From another document, with items this library has with other contents: asks.
            Command::Frames(FrameAction::PasteFrames) if let Some(src) = s.clip_conflict(false) => {
                self.lib_conflict = Some(extlib::ConflictAsk {
                    timeline: Some(false),
                    ..extlib::ConflictAsk::new((*src).clone())
                });
            }
            Command::Layer(session::LayerAction::Paste)
                if let Some(src) = s.clip_conflict(true) =>
            {
                self.lib_conflict = Some(extlib::ConflictAsk {
                    timeline: Some(true),
                    ..extlib::ConflictAsk::new((*src).clone())
                });
            }
            Command::Layer(session::LayerAction::Paste) => {
                if let Err(e) = s.paste_layers(Default::default()) {
                    self.status = e;
                }
            }
            Command::Frames(a) => {
                if matches!(a, FrameAction::CopyFrames | FrameAction::CutFrames) {
                    ctx.copy_text(format!("{PRODUCT} frames"));
                }
                if let Err(e) = s.frame_action(a) {
                    self.status = e;
                }
            }
            Command::Library(a) => {
                if let Err(e) = s.library_action(a) {
                    self.status = e;
                }
                self.library.invalidate();
                self.stage.invalidate();
            }
            Command::Layer(a) => {
                if let Err(e) = s.layer_action(a) {
                    self.status = e;
                }
            }
            Command::SelectAll => {
                s.select_all();
                self.stage.invalidate();
            }
            Command::TextOp(op) => properties::text_op(s, op),
            Command::SimpleButtons => {
                s.simple_buttons = !s.simple_buttons;
                s.button_state = None;
                self.stage.invalidate();
            }
            Command::DeselectAll => {
                s.selection.clear();
                s.parts.clear();
                s.path_pick = None;
                self.stage.invalidate();
            }
            Command::SelectStage => {
                s.selection.clear();
                s.parts.clear();
                self.stage.invalidate();
                if let Some(d) = &mut self.dock {
                    dock::focus_stage(d);
                }
            }
            Command::SelectAllFrames => {
                let n = s
                    .timeline()
                    .and_then(|t| t.layers.as_ref())
                    .map_or(0, |l| l.items.len());
                let count = s.frame_count();
                if n > 0 {
                    s.select_frames((0, n - 1), (0, count));
                }
            }
            Command::Transform(op) => {
                if let Err(e) = s.transform_selection(op) {
                    self.status = e;
                }
            }
            Command::Lib(a) => {
                let r = match a {
                    extlib::LibAct::ToLibrary { from, names } => {
                        match lib_source(&self.external, &self.others, from) {
                            Some(src) => {
                                if !ide_command::library::import_conflicts(&s.doc, &src, &names)
                                    .is_empty()
                                {
                                    self.lib_conflict = Some(extlib::ConflictAsk {
                                        src,
                                        names,
                                        stage: None,
                                        paste: None,
                                        how: Default::default(),
                                        timeline: None,
                                    });
                                    Ok(())
                                } else {
                                    s.import_items(&src, &names).map(|_| ())
                                }
                            }
                            None => Ok(()),
                        }
                    }
                    extlib::LibAct::ToStage { from, names, at } => {
                        match lib_source(&self.external, &self.others, from) {
                            Some(src) => {
                                if !ide_command::library::import_conflicts(&s.doc, &src, &names)
                                    .is_empty()
                                {
                                    self.lib_conflict = Some(extlib::ConflictAsk {
                                        src,
                                        names,
                                        stage: Some(at),
                                        paste: None,
                                        how: Default::default(),
                                        timeline: None,
                                    });
                                    Ok(())
                                } else {
                                    s.import_resolved(&src, &names, Default::default())
                                        .and_then(|placed| {
                                            if placed.len() > 1 {
                                                return s.place_items(&placed, at);
                                            }
                                            let ask =
                                                at.and_then(|a| s.drop_warning(&placed[0], a));
                                            match ask {
                                                Some(p) => {
                                                    s.warning = Some(p);
                                                    Ok(())
                                                }
                                                None => s.place_item(&placed[0], at),
                                            }
                                        })
                                }
                            }
                            None => Ok(()),
                        }
                    }
                    extlib::LibAct::Component { group, name } => {
                        match self.components.group(&group) {
                            Some(d) => s.add_component(d, &name),
                            None => Ok(()),
                        }
                    }
                    extlib::LibAct::V2Component(path) => std::fs::read(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))
                        .and_then(|b| {
                            ide_command::swc::V2Swc::read(&b)
                                .ok_or_else(|| format!("{}: not a V2 component", path.display()))
                        })
                        .and_then(|swc| s.add_v2_component(&swc)),
                    extlib::LibAct::As3Component(path) => std::fs::read(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))
                        .and_then(|b| s.add_as3_component(&b, &[], "Add Component")),
                };
                if let Err(e) = r {
                    self.status = e;
                }
            }
            Command::Motion(a) => {
                if let Err(e) = s.motion_act(a) {
                    self.status = e;
                }
            }
            Command::Panel(a) => {
                // The Movie Explorer's Cut, Copy, Paste and Clear: run once its element is
                // selected.
                let mut then = None;
                use panels::Act;
                let r = match a {
                    Act::Transform(f) => s.set_transform_props(&f),
                    Act::DuplicateTransform(f) => s.duplicate_and_transform(&f),
                    Act::RemoveTransform => {
                        s.transform_selection(ide_command::transform::Op::RemoveTransform)
                    }
                    Act::Nudge(dx, dy) => {
                        s.move_selection(dx, dy);
                        Ok(())
                    }
                    // The Info panel's W/H: scaled about the top-left corner or, with the grid's
                    // centre cell, about the transformation point.
                    Act::Resize(sx, sy, center) => {
                        let steps = s.history.position();
                        let before = panels::selection_bounds(s);
                        let pivot = if center {
                            s.selection_pivot()
                                .or(before.map(|b| ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0)))
                        } else {
                            before.map(|b| (b.0, b.1))
                        };
                        let r = s.transform_selection(ide_command::transform::Op::Scale(sx, sy));
                        if let (Some(a), Some(p), Some(b)) =
                            (before, pivot, panels::selection_bounds(s))
                        {
                            // Where the left and top go, scaled about the pivot.
                            let (x, y) = (p.0 + sx * (a.0 - p.0), p.1 + sy * (a.1 - p.1));
                            s.move_selection(x - b.0, y - b.1);
                        }
                        let n = s.history.position() - steps;
                        if n > 1 {
                            s.history.merge_last(n, "Transform");
                        }
                        r
                    }
                    Act::Scene(a) => s.scene_action(a),
                    Act::Access(f) => s.set_accessibility(f),
                    Act::ComponentParam(n, v) => s.set_component_param(&n, &v),
                    Act::BindingSchema(c, label) => s.set_binding_schema(c, label),
                    Act::Bindings(b, label) => s.set_scene_bindings(&b, label),
                    Act::ComponentHelp => {
                        self.help.open_at(Some("components-and-common-libraries"));
                        Ok(())
                    }
                    Act::ImportXmlSchema(i) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            let dir = s
                                .file
                                .as_ref()
                                .and_then(|f| f.parent().map(std::path::Path::to_path_buf))
                                .filter(|d| !d.as_os_str().is_empty())
                                .or_else(|| std::env::current_dir().ok())
                                .unwrap_or_default();
                            self.open = Some(OpenDialog {
                                xml_schema: Some(i),
                                ..OpenDialog::at(dir)
                            });
                        }
                        #[cfg(target_arch = "wasm32")]
                        let _ = i;
                        Ok(())
                    }
                    Act::Explore(a) => {
                        use movie_explorer::{EditOp, ExplorerAct as E};
                        match a {
                            E::FindInLibrary(name) => {
                                s.selected_item = Some(name.clone());
                                self.right_tab = 1;
                                self.show_request = Some(dock::Pane::Panel("LIBRARY".into()));
                                s.explore(E::FindInLibrary(name));
                                Ok(())
                            }
                            E::EditInPlace(t) => {
                                s.explore(E::Go(t));
                                let one = match s.selection[..] {
                                    [er] => Some(er),
                                    _ => None,
                                };
                                match one {
                                    Some(er) if s.edit_in_place(er) => {
                                        // Its contents selected.
                                        s.select_all();
                                        Ok(())
                                    }
                                    _ => {
                                        Err("Only a symbol instance can be edited in place.".into())
                                    }
                                }
                            }
                            E::Edit(t, op) => {
                                match &t[..] {
                                    [one] => s.explore(E::Go(one.clone())),
                                    _ => s.explore(E::Pick(t)),
                                }
                                then = Some(match op {
                                    EditOp::Cut => Command::Cut,
                                    EditOp::Copy => Command::Copy,
                                    EditOp::Paste => Command::Paste(false),
                                    EditOp::Clear => Command::Delete,
                                });
                                Ok(())
                            }
                            E::Rename(item, to) => {
                                s.library_action(session::LibraryAction::Rename(item, to))
                            }
                            E::Script(t) => {
                                self.show_request = Some(dock::Pane::Panel("ACTIONS".into()));
                                s.explore(E::Go(t));
                                Ok(())
                            }
                            E::SetText(t, text) => match t {
                                movie_explorer::Target::Element {
                                    timeline,
                                    layer,
                                    keyframe,
                                    element,
                                    ..
                                } => s.set_text_at(
                                    &ide_command::ElementPath {
                                        timeline,
                                        layer,
                                        keyframe,
                                        element: vec![element],
                                    },
                                    &text,
                                ),
                                _ => Ok(()),
                            },
                            E::RenameScene(i, name) => {
                                s.scene_action(session::SceneAction::Rename(i, name))
                            }
                            E::EditInNewWindow(name) => {
                                then = Some(Command::EditInNewWindow(Some(name)));
                                Ok(())
                            }
                            a => {
                                s.explore(a);
                                Ok(())
                            }
                        }
                    }
                    Act::GoToScene(i) => {
                        s.go_to_scene(i);
                        Ok(())
                    }
                };
                if let Err(e) = r {
                    self.status = e;
                }
                if let Some(c) = then {
                    self.run(ctx, c);
                }
            }
            Command::Shape(op) => {
                if let Err(e) = s.modify_shape(op) {
                    self.status = e;
                }
            }
            Command::DeleteEnvelope => {
                if let Err(e) = s.delete_envelope() {
                    self.status = e;
                }
            }
            Command::Combine(op) => {
                if let Err(e) = s.combine_selection(op) {
                    self.status = e;
                }
            }
            Command::Ungroup | Command::BreakApart => {
                if let Err(e) = s.take_apart_selection(matches!(c, Command::Ungroup)) {
                    self.status = e;
                }
            }
            Command::Rewind => {
                s.playing = false;
                s.set_frame(0);
            }
            Command::End => {
                s.playing = false;
                let n = s.frame_count();
                s.set_frame(n - 1);
            }
            Command::Step(d) => {
                s.playing = false;
                s.step(d);
            }
            Command::Scene(i) => s.go_to_scene(i),
            Command::EditSymbol(name) => s.edit_symbol(&name),
            Command::EditInPlace => {
                // The menus' Edit in Place leaves the symbol's contents selected (legacy 5.5).
                if s.selected_one().is_some_and(|er| s.edit_in_place(er)) {
                    s.select_all();
                } else {
                    self.status = "Select one symbol instance to edit in place.".into();
                }
            }
            Command::EditSelected => match s.selected_symbol() {
                Some(name) if s.selection.len() == 1 => s.edit_symbol(&name),
                // A group: group-editing mode.
                _ if s.selected_one().is_some_and(|er| s.enter_group(er)) => {}
                // A drawing object or primitive.
                _ if s.selected_one().is_some_and(|er| s.enter_drawing(er)) => {}
                // A text field: edited with the Text tool, the caret at its end.
                _ if s.selected_one().is_some_and(|er| s.edit_selected_text(er)) => {}
                _ => self.status = "Select one symbol instance or group to edit.".into(),
            },
            Command::EditAll => s.exit_to(0),
            Command::ExitTo(d) => s.exit_to(d),
            Command::Open
            | Command::CopySteps
            | Command::ReplaySteps
            | Command::ReplayScript(..)
            | Command::ClearHistory
            | Command::CompilerErrors(_)
            | Command::SaveSteps(_)
            | Command::PickScript
            | Command::ManageCommands
            | Command::FontEmbedding(..)
            | Command::CheckSpelling
            | Command::SpellingSetup
            | Command::FindAndReplace
            | Command::FindNext
            | Command::SwatchMenu(_)
            | Command::RunScript(_)
            | Command::Import(_)
            | Command::ImportVideo
            | Command::ImportWasm
            | Command::Quit
            | Command::New
            | Command::Publish
            | Command::Export(_)
            | Command::ExportSelection
            | Command::PublishSettings
            | Command::WarningOn(_)
            | Command::ScriptSettings
            | Command::EditDocumentClass
            | Command::SetDocumentClass(_)
            | Command::SwfLog
            | Command::CuePointsFile(_)
            | Command::ContentPathFile
            | Command::TestMovie
            | Command::TestScene
            | Command::ClearPublishCache(_)
            | Command::PlayOption(_)
            | Command::Save
            | Command::SaveAs
            | Command::DocumentSettings
            | Command::ConvertToSymbol
            | Command::ScaleRotateDialog
            | Command::EditGrid
            | Command::EditGuides
            | Command::EditSnapping
            | Command::SwapSymbol
            | Command::SwapBitmap
            | Command::DuplicateSymbol
            | Command::Lock
            | Command::UnlockAll
            | Command::ConvertToBitmap
            | Command::EditInNewWindow(_)
            | Command::CentrePoint3D(_)
            | Command::TraceBitmap
            | Command::ShowInLibrary
            | Command::AtFrame(..)
            | Command::FindLink(_)
            | Command::ToggleScrollable
            | Command::SwapVideo
            | Command::ShapeDialog(_)
            | Command::NewSymbol
            | Command::NewVideo
            | Command::LayerProperties
            | Command::ToggleTools
            | Command::ShowPanel(_)
            | Command::ShowSwfPanel(_)
            | Command::TogglePanel(_)
            | Command::ShowBottom(_)
            | Command::HidePanels
            | Command::Workspace(_)
            | Command::ResetWorkspace
            | Command::NewWorkspace
            | Command::ManageWorkspaces
            | Command::PanelFocus(_)
            | Command::ToggleController
            | Command::ToggleEditBar
            | Command::SaveOutput
            | Command::OpenExternalLibrary
            | Command::AddSnippet(_)
            | Command::Snippets(_)
            | Command::Preset(_)
            | Command::SaveSpanPreset
            | Command::EditWith(_)
            | Command::EditSource(_)
            | Command::EditClass(_)
            | Command::ComponentDefinition(_)
            | Command::SharedLibraryUrl
            | Command::ExportSymbolSwf(_)
            | Command::ExportSymbolSwc(_)
            | Command::ConvertToCompiledClip(_)
            | Command::BitmapProperties(_)
            | Command::VideoProperties(_)
            | Command::ClipProperties(_)
            | Command::UpdateSymbols(_)
            | Command::LibraryPaste(..)
            | Command::LibraryDuplicate(_)
            | Command::LibraryMoveTo(_)
            | Command::LibraryMoveAsk(..)
            | Command::UpdateMedia(_)
            | Command::LibraryIn(..)
            | Command::ToDocument(_)
            | Command::NewLibraryPanel
            | Command::Video(_)
            | Command::About
            | Command::Preferences
            | Command::KeyboardShortcuts
            | Command::CustomizeTools
            | Command::FontMapping
            | Command::Help
            | Command::CopyMotionAs3
            | Command::CopyFontName
            | Command::CopyMotionXml
            | Command::MotionXmlFile(_)
            | Command::OpenLibraryFile(_)
            | Command::OpenRecent(_)
            | Command::NewDialog
            | Command::CloseAll
            | Command::SwitchDocument(_)
            | Command::CloseDocument(_)
            | Command::NextDocument(_)
            | Command::SaveAll
            | Command::SaveAsTemplate
            | Command::Revert
            | Command::PublishPreview(_)
            | Command::SymbolProperties(_)
            | Command::OptimizeDialog
            | Command::AdvancedSmoothDialog
            | Command::AdvancedStraightenDialog
            | Command::DuplicateWindow
            | Command::GoTo(_)
            | Command::TogglePasteboard
            | Command::ToggleHideEdges
            | Command::ToggleTabOrder
            | Command::EditSymbols
            | Command::AddShapeHint
            | Command::RemoveAllHints
            | Command::RemoveShapeHint(_)
            | Command::ToggleShapeHints
            | Command::FileInfo => {}
        }
    }
}
