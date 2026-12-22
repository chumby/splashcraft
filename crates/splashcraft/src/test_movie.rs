//! Control ▸ Test Movie's window: the published SWF playing in the embedded player (`ide-player`),
//! titled with the SWF's name and sized to the stage, as legacy 5.5's. Its menus are legacy 5.5's
//! while the window is in front: View (zoom, Bandwidth Profiler and its graphs, Simulate Download
//! with the download settings, Quality), Control (play, rewind, loop, step), Debug (List Objects,
//! List Variables), Window; and the player's right-click menu.
//!
//! On the desktop it is a window of its own; in the browser egui shows it inside the page.

use crate::modal::{DialogButton as _, ShowModal as _};
use eframe::egui_wgpu::RenderState;
use ide_player::{Gpu, MoviePlayer, SwfStats, TestPlayer, wgpu};
use serde::{Deserialize, Serialize};

/// The download settings legacy 5.5 starts with: menu text and bytes a second.
const DOWNLOADS: [(&str, u32); 8] = [
    ("14.4", 1200),
    ("28.8", 2400),
    ("56K", 4800),
    ("DSL", 33400),
    ("T1", 134300),
    ("User Setting 6", 2400),
    ("User Setting 7", 2400),
    ("User Setting 8", 2400),
];

/// The Bandwidth Profiler's height when it opens (legacy 5.5's).
const PROFILER_HEIGHT: f32 = 218.0;

/// Test Movie's settings kept between tests, as legacy 5.5 keeps them: the settings folder's
/// `test-movie.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TestSettings {
    /// View ▸ Bandwidth Profiler.
    pub profiler: bool,
    /// View ▸ Frame By Frame Graph (else Streaming Graph).
    pub frame_by_frame: bool,
    /// View ▸ Download Settings: the one chosen.
    pub download: usize,
    /// The eight download settings: menu text and bytes a second.
    pub downloads: Vec<(String, u32)>,
}

impl Default for TestSettings {
    fn default() -> Self {
        Self {
            profiler: false,
            frame_by_frame: false,
            download: 2,
            downloads: DOWNLOADS
                .iter()
                .map(|(n, r)| ((*n).to_owned(), *r))
                .collect(),
        }
    }
}

impl TestSettings {
    fn file() -> Option<std::path::PathBuf> {
        crate::spelling::config_dir().map(|d| d.join("test-movie.json"))
    }

    pub fn load() -> Self {
        let mut s: Self = Self::file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if s.downloads.len() != DOWNLOADS.len() {
            s.downloads = Self::default().downloads;
        }
        s.download = s.download.min(DOWNLOADS.len() - 1);
        s
    }

    fn save(&self) {
        let Some(p) = Self::file() else { return };
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = crate::write_file(p, t);
        }
    }

    /// The chosen download's bytes a second.
    fn rate(&self) -> u32 {
        self.downloads
            .get(self.download)
            .map_or(4800, |d| d.1)
            .max(1)
    }
}

/// A download setting as its menu shows it: "56K (4.7 KB/s)".
fn download_label(name: &str, rate: u32) -> String {
    format!("{name} ({:.1} KB/s)", f64::from(rate) / 1024.0)
}

/// Kilobytes as the profiler shows them: whole ones, truncated.
fn kb(bytes: u64) -> u64 {
    bytes / 1024
}

/// What the Test Movie window asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum TestAct {
    /// Debug ▸ List Objects / List Variables: the Output panel's new text.
    List(String),
    /// Window ▸ Output.
    ShowOutput,
    /// Window ▸ Controller.
    Controller,
    /// Window ▸ the document: the app's window to the front.
    Document,
    /// The window's File and Help items that are the app's own.
    App(AppAct),
}

/// The Test Movie window's File and Help items that the app carries out (legacy 5.5's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppAct {
    New,
    Open,
    /// File ▸ Open Recent ▸ the nth of [`TestMovie::recent`].
    Recent(usize),
    CloseAll,
    SaveAll,
    Help,
    About,
}

/// A command of the window's menus, right-click menu or shortcuts.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    ZoomIn,
    ZoomOut,
    Hundred,
    ShowAll,
    Profiler,
    Streaming,
    FrameByFrame,
    Simulate,
    Download(usize),
    Customize,
    Quality(u8),
    Redraw,
    /// An item of the movie's right-click menu (its own, or a text field's), by place.
    MenuItem(usize),
    PlayStop,
    Rewind,
    Loop,
    Forward,
    Back,
    KeysOff,
    ListObjects,
    ListVariables,
    Output,
    Controller,
    Document,
    Close,
    App(AppAct),
}

/// The window's commands with a place in Keyboard Shortcuts' Test Movie Menu Commands
/// (`crate::shortcuts`, legacy 5.5's keys; ⌘ there is Ctrl here).
fn act_ids() -> Vec<(&'static str, Act)> {
    let mut v = vec![
        ("Test Movie ▸ File ▸ Close", Act::Close),
        ("Test Movie ▸ View ▸ Zoom In", Act::ZoomIn),
        ("Test Movie ▸ View ▸ Zoom Out", Act::ZoomOut),
        ("Test Movie ▸ View ▸ Magnification ▸ 100%", Act::Hundred),
        ("Test Movie ▸ View ▸ Magnification ▸ Show All", Act::ShowAll),
        ("Test Movie ▸ View ▸ Bandwidth Profiler", Act::Profiler),
        ("Test Movie ▸ View ▸ Streaming Graph", Act::Streaming),
        (
            "Test Movie ▸ View ▸ Frame By Frame Graph",
            Act::FrameByFrame,
        ),
        ("Test Movie ▸ View ▸ Simulate Download", Act::Simulate),
        ("Test Movie ▸ View ▸ Show Redraw Regions", Act::Redraw),
        (
            "Test Movie ▸ View ▸ Download Settings ▸ Customize…",
            Act::Customize,
        ),
        ("Test Movie ▸ Control ▸ Play", Act::PlayStop),
        ("Test Movie ▸ Control ▸ Rewind", Act::Rewind),
        ("Test Movie ▸ Control ▸ Loop", Act::Loop),
        (
            "Test Movie ▸ Control ▸ Step Forward One Frame",
            Act::Forward,
        ),
        ("Test Movie ▸ Control ▸ Step Backward One Frame", Act::Back),
        (
            "Test Movie ▸ Control ▸ Disable Keyboard Shortcuts",
            Act::KeysOff,
        ),
        ("Test Movie ▸ Debug ▸ List Objects", Act::ListObjects),
        ("Test Movie ▸ Debug ▸ List Variables", Act::ListVariables),
        ("Test Movie ▸ Window ▸ Controller", Act::Controller),
        ("Test Movie ▸ Window ▸ Output", Act::Output),
    ];
    for (i, l) in DOWNLOAD_IDS.iter().enumerate() {
        v.push((*l, Act::Download(i)));
    }
    for (i, l) in [
        "Test Movie ▸ View ▸ Quality ▸ Low",
        "Test Movie ▸ View ▸ Quality ▸ Medium",
        "Test Movie ▸ View ▸ Quality ▸ High",
    ]
    .into_iter()
    .enumerate()
    {
        v.push((l, Act::Quality(i as u8)));
    }
    v
}

/// View ▸ Download Settings' rows in Keyboard Shortcuts (by place: the names can be changed).
const DOWNLOAD_IDS: [&str; 8] = [
    "Test Movie ▸ View ▸ Download Settings ▸ 14.4 (1.2 KB/s)",
    "Test Movie ▸ View ▸ Download Settings ▸ 28.8 (2.3 KB/s)",
    "Test Movie ▸ View ▸ Download Settings ▸ 56K (4.7 KB/s)",
    "Test Movie ▸ View ▸ Download Settings ▸ DSL (32.6 KB/s)",
    "Test Movie ▸ View ▸ Download Settings ▸ T1 (131.2 KB/s)",
    "Test Movie ▸ View ▸ Download Settings ▸ User Setting 6 (2.3 KB/s)",
    "Test Movie ▸ View ▸ Download Settings ▸ User Setting 7 (2.3 KB/s)",
    "Test Movie ▸ View ▸ Download Settings ▸ User Setting 8 (2.3 KB/s)",
];

/// The window's keyboard shortcuts, in the shortcut set in use.
fn shortcuts() -> Vec<(egui::KeyboardShortcut, Act)> {
    let mut v = Vec::new();
    for (id, act) in act_ids() {
        for k in crate::shortcuts::keys(id) {
            v.push((k, act));
            // Ctrl+= is Ctrl++ on keyboards that send the plus.
            if k.logical_key == egui::Key::Equals {
                v.push((
                    egui::KeyboardShortcut::new(k.modifiers, egui::Key::Plus),
                    act,
                ));
            }
        }
    }
    v
}

/// The text a menu shows for a shortcut of `act`.
fn shortcut_text(ctx: &egui::Context, act: Act) -> Option<String> {
    shortcuts()
        .into_iter()
        .find(|(_, a)| *a == act)
        .map(|(k, _)| ctx.format_shortcut(&k))
}

/// The Customize… dialog's fields while it is open.
#[derive(Debug, Clone)]
struct Customize {
    rows: Vec<(String, String)>,
}

/// A movie being tested.
pub struct TestMovie {
    /// The window's title: the SWF's name.
    pub name: String,
    /// Shown in a tab beside the documents instead of a window of its own (Preferences ▸
    /// General ▸ Open test movie in tabs, as it was when the test began).
    pub in_tab: bool,
    /// The SWF's folder: what it loads is read from there.
    folder: Option<std::path::PathBuf>,
    /// The system's fonts, for the movie's device fonts.
    fonts: Option<ide_player::DeviceFonts>,
    /// The stage size (logical pixels): the movie area's size when it opens.
    size: egui::Vec2,
    view: PlayerView<MoviePlayer>,
    swf: Vec<u8>,
    stats: Option<SwfStats>,
    settings: TestSettings,
    /// Control ▸ Loop.
    looping: bool,
    /// Control ▸ Disable Keyboard Shortcuts.
    keys_off: bool,
    /// View ▸ Simulate Download: when it started (`egui::InputState::time`), and whether
    /// all has arrived.
    simulate: Option<(f64, bool)>,
    customize: Option<Customize>,
    /// The height added to the window for its menu bar and profiler so far.
    added: f32,
    /// The window of the movie tested before is this one's: it comes to the front, and has to
    /// be given its size when that movie's was another.
    front: bool,
    resize: bool,
    /// Where the right-click menu was opened (a fraction of the zoomed movie), for Zoom In.
    menu_at: Option<egui::Vec2>,
    /// The movie's part of the right-click menu, taken when it opened.
    movie_menu: Option<ide_player::MovieMenu>,
    /// The movie's `FileReference` dialog, open until answered.
    file_dialog: Option<Box<crate::file_dialog::OpenDialog>>,
    /// File ▸ Open Recent's documents (the app's, set before each frame).
    pub recent: Vec<std::path::PathBuf>,
}

/// A player shown in an area of the UI (Test Movie's window, a Window SWF panel): its
/// texture, input and clock.
pub struct PlayerView<P: TestPlayer> {
    pub player: P,
    /// The player's texture as egui knows it, and the texture it was made from.
    image: Option<(egui::TextureId, wgpu::Texture)>,
    /// `egui::InputState::time` at the last tick.
    last: Option<f64>,
    hovered: bool,
    focused: bool,
    /// It asks for the keys at the next frame (just opened, its tab chosen).
    pub takes_keys: bool,
    /// The magnification over the fitted movie (1: all of it shows), a power of two.
    pub zoom: f32,
    /// The shown part's centre, as a fraction of the zoomed movie (0.5, 0.5: the middle).
    pub center: egui::Vec2,
    /// A right-click opens the window's menu instead of going to the movie (Test Movie).
    pub menu_on_secondary: bool,
    /// The clock stands still (the Test Movie window's menu is open).
    pub paused: bool,
    /// View ▸ Show Redraw Regions while it is on.
    pub redraw: Option<ide_player::redraw::RedrawRegions>,
    /// The player's size in physical pixels when last drawn (a new size redraws it all).
    drawn_size: (u32, u32),
}

/// The app's device as the player takes it.
pub fn gpu(rs: &RenderState) -> Gpu {
    Gpu {
        instance: rs.instance.clone(),
        adapter: rs.adapter.clone(),
        device: rs.device.clone(),
        queue: rs.queue.clone(),
    }
}

impl std::fmt::Debug for TestMovie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestMovie")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl TestMovie {
    /// Starts `swf` (named `name`, in `folder`) on the app's device, showing it at `size`
    /// (the stage).
    pub fn new(
        rs: &RenderState,
        swf: &[u8],
        name: &str,
        folder: Option<std::path::PathBuf>,
        fonts: Option<ide_player::DeviceFonts>,
        size: egui::Vec2,
        ppp: f32,
    ) -> Result<Self, String> {
        let view = Self::start(rs, swf, name, folder.as_deref(), fonts.clone(), size, ppp)?;
        Ok(Self {
            name: name.to_owned(),
            in_tab: false,
            folder,
            fonts,
            size,
            view,
            swf: swf.to_vec(),
            stats: SwfStats::of(swf),
            settings: TestSettings::load(),
            looping: true,
            keys_off: false,
            simulate: None,
            recent: Vec::new(),
            customize: None,
            added: 0.0,
            front: false,
            resize: false,
            menu_at: None,
            movie_menu: None,
            file_dialog: None,
        })
    }

    /// The window's movie size and the height added to it, for the movie tested next.
    pub fn window(&self) -> Option<(egui::Vec2, f32)> {
        (!self.in_tab).then_some((self.size, self.added))
    }

    /// Shows in the window a movie before had (its [`Self::window`]), if there is one.
    pub fn in_window_of(&mut self, before: Option<(egui::Vec2, f32)>) {
        if let Some((size, added)) = before {
            self.front = true;
            self.resize = size != self.size;
            self.added = added;
        }
    }

    fn start(
        rs: &RenderState,
        swf: &[u8],
        name: &str,
        folder: Option<&std::path::Path>,
        fonts: Option<ide_player::DeviceFonts>,
        size: egui::Vec2,
        ppp: f32,
    ) -> Result<PlayerView<MoviePlayer>, String> {
        let px = (
            (size.x * ppp).round().max(1.0) as u32,
            (size.y * ppp).round().max(1.0) as u32,
        );
        let player = MoviePlayer::new(&gpu(rs), swf, name, folder, fonts, px, f64::from(ppp))?;
        let mut view = PlayerView::new(player);
        view.menu_on_secondary = true;
        Ok(view)
    }

    /// Shows the window for a frame. `document`: the app's document's name (the Window
    /// menu's first entry); `controller`: whether the Controller shows. Returns `trace()`
    /// output since the last frame, whether the window was closed, and what it asks of the
    /// app.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        rs: &RenderState,
        document: Option<&str>,
        controller: bool,
    ) -> (String, bool, Vec<TestAct>) {
        let mut closed = false;
        let mut acts = Vec::new();
        let id = egui::ViewportId::from_hash_of("test_movie");
        let builder = egui::ViewportBuilder::default()
            .with_title(&self.name)
            .with_inner_size(self.size)
            .with_min_inner_size([32.0, 32.0]);
        let (title, size) = (self.name.clone(), self.size);
        ctx.show_viewport_immediate(id, builder, |ctx, class| {
            let embedded = class == egui::ViewportClass::EmbeddedWindow;
            if embedded {
                // The browser (or a platform without windows): an egui window in the app.
                let mut open = true;
                egui::Window::new(&title)
                    .id(egui::Id::new("test_movie_window"))
                    .open(&mut open)
                    .default_size(size)
                    .resizable(true)
                    .show(ctx, |ui| {
                        closed |= self.run(ui, rs, true, document, controller, &mut acts);
                    });
                closed |= !open;
            } else {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        closed |= self.run(ui, rs, false, document, controller, &mut acts);
                    });
                closed |= ctx.input(|i| i.viewport().close_requested());
            }
            self.customize_dialog(ctx);
            self.file_dialogs(ctx);
        });
        let out = self.after(ctx, rs, closed);
        (out, closed, acts)
    }

    /// The movie's tab comes to the front: the keys are the movie's.
    pub fn take_keys(&mut self) {
        self.view.takes_keys = true;
    }

    /// Shows the movie in `ui`, a tab beside the documents (Preferences ▸ General ▸ Open test movie
    /// in tabs), for a frame; returns as [`TestMovie::show`] does.
    pub fn show_in(
        &mut self,
        ui: &mut egui::Ui,
        rs: &RenderState,
        document: Option<&str>,
        controller: bool,
    ) -> (String, bool, Vec<TestAct>) {
        let mut acts = Vec::new();
        let closed = self.run(ui, rs, true, document, controller, &mut acts);
        self.customize_dialog(ui.ctx());
        self.file_dialogs(ui.ctx());
        let out = self.after(ui.ctx(), rs, closed);
        (out, closed, acts)
    }

    /// The contents for a frame and the commands picked: whether Close was.
    fn run(
        &mut self,
        ui: &mut egui::Ui,
        rs: &RenderState,
        embedded: bool,
        document: Option<&str>,
        controller: bool,
        acts: &mut Vec<TestAct>,
    ) -> bool {
        let mut closed = false;
        let picked = self.body(ui, rs, embedded, document, controller);
        for act in picked {
            match act {
                Act::Close => closed = true,
                act => self.act(act, ui.ctx(), rs, acts),
            }
        }
        closed
    }

    /// After a frame: the next tick asked for, the player let go of when `closed`, what it
    /// copied or opened passed on; returns its `trace()` output.
    fn after(&mut self, ctx: &egui::Context, rs: &RenderState, closed: bool) -> String {
        let next = self.view.player.time_to_next_tick();
        ctx.request_repaint_after_for(
            std::time::Duration::from_secs_f64(next.min(1.0)),
            egui::ViewportId::ROOT,
        );
        if closed {
            self.close(rs);
        }
        // getURL / navigateToURL: the browser opens the page, as from legacy 5.5's Test Movie.
        if let Some(text) = self.view.player.take_copied() {
            ctx.copy_text(text);
        }
        for n in self.view.player.take_navigations() {
            ctx.open_url(egui::OpenUrl {
                url: n.url,
                new_tab: n.target != "_self",
            });
        }
        self.view.player.take_output()
    }

    /// `FileReference.browse()` / `save()`: the app's file dialog, in the SWF's folder, its answer
    /// handed back to the movie.
    fn file_dialogs(&mut self, ctx: &egui::Context) {
        use crate::file_dialog::{OpenDialog, Outcome, Recents};
        if let Some(req) = self.view.player.take_file_request() {
            let dir = self
                .folder
                .clone()
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_default();
            let mut d = OpenDialog::at(dir);
            if let ide_player::FileRequest::Save { name } = &req {
                d.save = Some(name.clone());
            }
            d.movie = Some(req);
            self.file_dialog = Some(Box::new(d));
        }
        let Some(d) = &mut self.file_dialog else {
            return;
        };
        // The movie's dialog lists no recent places of the app's.
        let mut recents = Recents::default();
        match d.show(ctx, &mut recents, self.folder.as_deref()) {
            Outcome::Open => {}
            Outcome::Cancel => {
                self.view.player.answer_file(Vec::new());
                self.file_dialog = None;
            }
            Outcome::Chosen(p) => {
                let files = d.chosen_files(p);
                self.view.player.answer_file(files);
                self.file_dialog = None;
            }
        }
    }

    /// The window's contents: menu bar, profiler, movie; returns the commands chosen.
    fn body(
        &mut self,
        ui: &mut egui::Ui,
        rs: &RenderState,
        embedded: bool,
        document: Option<&str>,
        controller: bool,
    ) -> Vec<Act> {
        let mut picked = Vec::new();
        let ctx = ui.ctx().clone();
        // Shortcuts, before the movie sees the keys (unless they are turned off).
        // In a tab they are the movie's also when no other field has the keys.
        let free = self.in_tab && !ctx.egui_wants_keyboard_input() && !crate::modal::is_open(&ctx);
        if !embedded || free || self.view_focused() {
            for (k, act) in shortcuts() {
                let off = self.keys_off && !matches!(act, Act::Close | Act::KeysOff);
                if !off && ctx.input_mut(|i| i.consume_shortcut(&k)) {
                    picked.push(act);
                }
            }
        }
        let frames = self.view.player.frames().unwrap_or_default();
        if std::mem::take(&mut self.front) && !embedded {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let menu_top = ui.cursor().top();
        egui::MenuBar::new().ui(ui, |ui| {
            self.menus(ui, &frames, document, controller, &mut picked);
        });
        let mut extra = ui.cursor().top() - menu_top;
        if self.settings.profiler {
            let r = egui::Panel::top("test_movie_profiler")
                .resizable(true)
                .default_size(PROFILER_HEIGHT)
                .show(ui, |ui| self.profiler(ui, &frames));
            extra += r.response.rect.height();
        }
        // The window grows by what its menu bar and profiler take, so the movie keeps its size (as
        // legacy 5.5's grows by the profiler).
        if !embedded && std::mem::take(&mut self.resize) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                self.size + egui::vec2(0.0, extra),
            ));
            self.added = extra;
        } else if !embedded && (extra - self.added).abs() > 0.5 {
            let inner = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
            if let Some(inner) = inner {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                    inner + egui::vec2(0.0, extra - self.added),
                ));
            }
            self.added = extra;
        }
        self.tick_download(&ctx);
        let response = self.view.show(ui, rs, embedded);
        if response.secondary_clicked() {
            self.menu_at = response.interact_pointer_pos().map(|p| {
                let rel = (p - response.rect.center()) / response.rect.size();
                self.view.center + rel / self.view.zoom
            });
            // What the movie puts on its menu at the pointer (its `menuSelect` runs now).
            self.movie_menu = Some(self.view.player.context_menu());
        }
        response.context_menu(|ui| self.context_menu(ui, &frames, &mut picked));
        picked
    }

    /// Whether the keys go to the movie.
    pub fn view_focused(&self) -> bool {
        self.view.focused
    }

    /// Control ▸ Disable Keyboard Shortcuts.
    pub fn keys_off(&self) -> bool {
        self.keys_off
    }

    /// The window's menus (legacy 5.5's File, View, Control, Debug and Window while the Test Movie
    /// window is in front; their items that SplashCraft's player can't do are greyed).
    fn menus(
        &mut self,
        ui: &mut egui::Ui,
        frames: &ide_player::Frames,
        document: Option<&str>,
        controller: bool,
        picked: &mut Vec<Act>,
    ) {
        let ctx = ui.ctx().clone();
        let item = |ui: &mut egui::Ui, label: &str, act: Act, on: bool, enabled: bool| {
            let mut b = egui::Button::new(label).selected(on);
            if let Some(k) = shortcut_text(&ctx, act) {
                b = b.shortcut_text(k);
            }
            ui.add_enabled(enabled, b).clicked()
        };
        let greyed = |ui: &mut egui::Ui, label: &str| {
            ui.add_enabled(false, egui::Button::new(label));
        };
        // File and Edit as legacy 5.5's: the app's New, Open, Open Recent, Close All and Save All;
        // saving, printing and Edit greyed.
        ui.menu_button("File", |ui| {
            if ui.button("New...").clicked() {
                picked.push(Act::App(AppAct::New));
            }
            if ui.button("Open...").clicked() {
                picked.push(Act::App(AppAct::Open));
            }
            ui.add_enabled_ui(!self.recent.is_empty(), |ui| {
                ui.menu_button("Open Recent", |ui| {
                    for (i, p) in self.recent.iter().enumerate() {
                        let name = p.file_name().map_or_else(
                            || p.display().to_string(),
                            |n| n.to_string_lossy().into_owned(),
                        );
                        if ui
                            .button(format!("{} {name}", i + 1))
                            .on_hover_text(p.display().to_string())
                            .clicked()
                        {
                            picked.push(Act::App(AppAct::Recent(i)));
                        }
                    }
                });
            });
            if item(ui, "Close", Act::Close, false, true) {
                picked.push(Act::Close);
            }
            if ui.button("Close All").clicked() {
                picked.push(Act::App(AppAct::CloseAll));
            }
            ui.separator();
            for l in ["Save", "Save As...", "Save as Template..."] {
                greyed(ui, l);
            }
            if ui.button("Save All").clicked() {
                picked.push(Act::App(AppAct::SaveAll));
            }
            ui.separator();
            greyed(ui, "Page Setup...");
            greyed(ui, "Print...");
            ui.separator();
            greyed(ui, "Send...");
        });
        ui.menu_button("Edit", |ui| {
            greyed(ui, "Undo");
            greyed(ui, "Redo");
            ui.separator();
            for l in ["Cut", "Copy", "Paste", "Clear"] {
                greyed(ui, l);
            }
            ui.separator();
            greyed(ui, "Select All");
        });
        let zoom = self.view.zoom;
        let profiler = self.settings.profiler;
        let fbf = self.settings.frame_by_frame;
        ui.menu_button("View", |ui| {
            if item(ui, "Zoom In", Act::ZoomIn, false, self.can_zoom_in(ui)) {
                picked.push(Act::ZoomIn);
            }
            if item(ui, "Zoom Out", Act::ZoomOut, false, zoom > 1.0) {
                picked.push(Act::ZoomOut);
            }
            ui.menu_button("Magnification", |ui| {
                for l in ["25%", "50%"] {
                    greyed(ui, l);
                }
                if item(ui, "100%", Act::Hundred, zoom == 1.0, true) {
                    picked.push(Act::Hundred);
                }
                for l in ["200%", "400%", "800%"] {
                    greyed(ui, l);
                }
                ui.separator();
                greyed(ui, "Show Frame");
                if item(ui, "Show All", Act::ShowAll, false, true) {
                    picked.push(Act::ShowAll);
                }
            });
            ui.separator();
            if item(ui, "Bandwidth Profiler", Act::Profiler, profiler, true) {
                picked.push(Act::Profiler);
            }
            if item(ui, "Streaming Graph", Act::Streaming, !fbf, profiler) {
                picked.push(Act::Streaming);
            }
            if item(ui, "Frame By Frame Graph", Act::FrameByFrame, fbf, profiler) {
                picked.push(Act::FrameByFrame);
            }
            ui.separator();
            if item(
                ui,
                "Simulate Download",
                Act::Simulate,
                self.simulate.is_some(),
                true,
            ) {
                picked.push(Act::Simulate);
            }
            ui.menu_button("Download Settings", |ui| {
                for (i, (name, rate)) in self.settings.downloads.iter().enumerate() {
                    let on = i == self.settings.download;
                    if ui
                        .add(egui::Button::new(download_label(name, *rate)).selected(on))
                        .clicked()
                    {
                        picked.push(Act::Download(i));
                    }
                }
                if ui.button("Customize...").clicked() {
                    picked.push(Act::Customize);
                }
            });
            ui.separator();
            self.quality_menu(ui, picked);
            ui.separator();
            let on = self.view.redraw.is_some();
            if item(ui, "Show Redraw Regions", Act::Redraw, on, true) {
                picked.push(Act::Redraw);
            }
        });
        ui.menu_button("Control", |ui| {
            let label = if frames.playing { "Stop" } else { "Play" };
            if item(ui, label, Act::PlayStop, false, true) {
                picked.push(Act::PlayStop);
            }
            if item(ui, "Rewind", Act::Rewind, false, true) {
                picked.push(Act::Rewind);
            }
            ui.separator();
            if item(ui, "Loop", Act::Loop, self.looping, true) {
                picked.push(Act::Loop);
            }
            ui.separator();
            if item(ui, "Step Forward One Frame", Act::Forward, false, true) {
                picked.push(Act::Forward);
            }
            if item(ui, "Step Backward One Frame", Act::Back, false, true) {
                picked.push(Act::Back);
            }
            ui.separator();
            if item(
                ui,
                "Disable Keyboard Shortcuts",
                Act::KeysOff,
                self.keys_off,
                true,
            ) {
                picked.push(Act::KeysOff);
            }
        });
        ui.menu_button("Debug", |ui| {
            for l in ["Continue", "End Debug Session"] {
                greyed(ui, l);
            }
            ui.separator();
            for l in ["Step In", "Step Over", "Step Out"] {
                greyed(ui, l);
            }
            ui.separator();
            for l in ["Toggle Breakpoint", "Remove All Breakpoints"] {
                greyed(ui, l);
            }
            ui.separator();
            ui.add_enabled_ui(false, |ui| {
                ui.menu_button("Begin Remote Debug Session", |ui| {
                    greyed(ui, "ActionScript 3.0");
                    greyed(ui, "ActionScript 2.0");
                });
            });
            ui.separator();
            if item(ui, "List Objects", Act::ListObjects, false, true) {
                picked.push(Act::ListObjects);
            }
            if item(ui, "List Variables", Act::ListVariables, false, true) {
                picked.push(Act::ListVariables);
            }
        });
        ui.menu_button("Window", |ui| {
            if item(ui, "Controller", Act::Controller, controller, true) {
                picked.push(Act::Controller);
            }
            ui.separator();
            greyed(ui, "ActionScript 2.0 Debugger");
            if item(ui, "Output", Act::Output, false, true) {
                picked.push(Act::Output);
            }
            ui.separator();
            greyed(ui, "Combine as Tabs");
            ui.separator();
            let mut n = 1;
            if let Some(doc) = document {
                if ui.button(format!("{n} {doc}")).clicked() {
                    picked.push(Act::Document);
                }
                n += 1;
            }
            let _ = ui.add(egui::Button::new(format!("{n} {}", self.name)).selected(true));
        });
        ui.menu_button("Help", |ui| {
            if ui.button("SplashCraft Help").clicked() {
                picked.push(Act::App(AppAct::Help));
            }
            if ui.button("About SplashCraft").clicked() {
                picked.push(Act::App(AppAct::About));
            }
        });
    }

    fn quality_menu(&mut self, ui: &mut egui::Ui, picked: &mut Vec<Act>) {
        let q = self.view.player.quality();
        ui.menu_button("Quality", |ui| {
            for (i, l) in ["Low", "Medium", "High"].into_iter().enumerate() {
                if ui
                    .add(egui::Button::new(l).selected(q == i as u8))
                    .clicked()
                {
                    picked.push(Act::Quality(i as u8));
                }
            }
        });
    }

    fn can_zoom_in(&self, ui: &egui::Ui) -> bool {
        let ppp = ui.ctx().pixels_per_point();
        self.view.zoom < PlayerView::<MoviePlayer>::max_zoom(self.size, ppp, 8192.0)
    }

    /// The player's right-click menu (SWF Player's; Print… and its settings dialogs are greyed, as
    /// is what SplashCraft's player can't do).
    /// The right-click menu, as legacy 5.5's Test Movie player builds it: over a selectable text
    /// field, its Cut, Copy, Paste, Delete | Select All; otherwise the movie's own items, then the
    /// player's sections the movie allows (a one-frame movie: no Play/Loop/Rewind/Forward/Back;
    /// `hideBuiltInItems()`: none), then Show Redraw Regions and Debugger. Settings... and Global
    /// Settings... always end it.
    fn context_menu(
        &mut self,
        ui: &mut egui::Ui,
        frames: &ide_player::Frames,
        picked: &mut Vec<Act>,
    ) {
        use ide_player::MenuKind;
        let menu = self
            .movie_menu
            .clone()
            .unwrap_or_else(|| ide_player::MovieMenu {
                items: Vec::new(),
                builtins: Some(ide_player::BuiltIns {
                    zoom: true,
                    quality: true,
                    play: frames.total > 1,
                    loop_: frames.total > 1,
                    rewind: frames.total > 1,
                    forward_and_back: frames.total > 1,
                    print: true,
                }),
            });
        let mut items = |ui: &mut egui::Ui, kind: MenuKind| {
            let mut first = true;
            for (i, it) in menu
                .items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.kind == kind)
            {
                if it.separator_before && !first {
                    ui.separator();
                }
                first = false;
                if ui
                    .add_enabled(it.enabled, egui::Button::new(it.caption.as_str()))
                    .clicked()
                {
                    picked.push(Act::MenuItem(i));
                }
            }
            !first
        };
        let Some(b) = menu.builtins else {
            // A text field's menu.
            if items(ui, MenuKind::Text) {
                ui.separator();
            }
            ui.add_enabled(false, egui::Button::new("Settings..."));
            ui.add_enabled(false, egui::Button::new("Global Settings..."));
            return;
        };
        if items(ui, MenuKind::Custom) {
            ui.separator();
        }
        let zoom = self.view.zoom;
        if b.zoom {
            if ui
                .add_enabled(self.can_zoom_in(ui), egui::Button::new("Zoom In"))
                .clicked()
            {
                if let Some(at) = self.menu_at {
                    self.view.center = at;
                }
                picked.push(Act::ZoomIn);
            }
            if ui
                .add_enabled(zoom > 1.0, egui::Button::new("Zoom Out"))
                .clicked()
            {
                picked.push(Act::ZoomOut);
            }
            if ui
                .add(egui::Button::new("100%").selected(zoom == 1.0))
                .clicked()
            {
                picked.push(Act::Hundred);
            }
            if ui.button("Show All").clicked() {
                picked.push(Act::ShowAll);
            }
            ui.separator();
        }
        if b.quality {
            self.quality_menu(ui, picked);
            ui.separator();
        }
        if b.play || b.loop_ {
            if b.play
                && ui
                    .add(egui::Button::new("Play").selected(frames.playing))
                    .clicked()
            {
                picked.push(Act::PlayStop);
            }
            if b.loop_
                && ui
                    .add(egui::Button::new("Loop").selected(self.looping))
                    .clicked()
            {
                picked.push(Act::Loop);
            }
            ui.separator();
        }
        if b.rewind || b.forward_and_back {
            if b.rewind && ui.button("Rewind").clicked() {
                picked.push(Act::Rewind);
            }
            if b.forward_and_back {
                if ui.button("Forward").clicked() {
                    picked.push(Act::Forward);
                }
                if ui.button("Back").clicked() {
                    picked.push(Act::Back);
                }
            }
            ui.separator();
        }
        if b.print {
            ui.add_enabled(false, egui::Button::new("Print..."));
            ui.separator();
        }
        if ui
            .add(egui::Button::new("Show Redraw Regions").selected(self.view.redraw.is_some()))
            .clicked()
        {
            picked.push(Act::Redraw);
        }
        ui.add_enabled(false, egui::Button::new("Debugger"));
        ui.separator();
        ui.add_enabled(false, egui::Button::new("Settings..."));
        ui.add_enabled(false, egui::Button::new("Global Settings..."));
    }

    /// Carries out a command.
    fn act(&mut self, act: Act, ctx: &egui::Context, rs: &RenderState, acts: &mut Vec<TestAct>) {
        if let Act::App(a) = act {
            acts.push(TestAct::App(a));
            return;
        }
        let player = &mut self.view.player;
        match act {
            Act::ZoomIn => {
                let max =
                    PlayerView::<MoviePlayer>::max_zoom(self.size, ctx.pixels_per_point(), 8192.0);
                self.view.zoom = (self.view.zoom * 2.0).min(max);
            }
            Act::ZoomOut => self.view.zoom = (self.view.zoom / 2.0).max(1.0),
            Act::Hundred | Act::ShowAll => {
                self.view.zoom = 1.0;
                self.view.center = egui::vec2(0.5, 0.5);
            }
            Act::Profiler => {
                self.settings.profiler = !self.settings.profiler;
                self.settings.save();
            }
            Act::Streaming | Act::FrameByFrame => {
                if self.settings.profiler {
                    self.settings.frame_by_frame = act == Act::FrameByFrame;
                    self.settings.save();
                }
            }
            Act::Simulate => {
                if self.simulate.take().is_some() {
                    player.set_byte_cap(None);
                } else {
                    // The movie starts again, loading at the download's rate.
                    let ppp = ctx.pixels_per_point();
                    if let Ok(mut view) = Self::start(
                        rs,
                        &self.swf,
                        &self.name,
                        self.folder.as_deref(),
                        self.fonts.clone(),
                        self.size,
                        ppp,
                    ) {
                        view.player.set_byte_cap(Some(0));
                        view.player.set_loop(self.looping);
                        view.zoom = self.view.zoom;
                        view.center = self.view.center;
                        // Quality and Show Redraw Regions stay as chosen.
                        view.player.set_quality(self.view.player.quality());
                        view.redraw = (self.view.redraw)
                            .as_ref()
                            .map(|_| ide_player::redraw::RedrawRegions::default());
                        self.view.close(rs);
                        self.view = view;
                        self.simulate = Some((ctx.input(|i| i.time), false));
                    }
                }
            }
            Act::Download(i) => {
                self.settings.download = i;
                self.settings.save();
            }
            Act::Customize => {
                self.customize = Some(Customize {
                    rows: self
                        .settings
                        .downloads
                        .iter()
                        .map(|(n, r)| (n.clone(), r.to_string()))
                        .collect(),
                });
            }
            Act::Quality(q) => player.set_quality(q),
            Act::MenuItem(i) => player.menu_item(i),
            // Off by default in every new window, as legacy 5.5's; turned off, the whole movie is
            // drawn again (no outlines).
            Act::Redraw => {
                self.view.redraw = match self.view.redraw.take() {
                    Some(_) => None,
                    None => Some(ide_player::redraw::RedrawRegions::default()),
                };
            }
            Act::PlayStop => {
                let playing = player.frames().is_some_and(|f| f.playing);
                player.set_playing(!playing);
            }
            Act::Rewind => player.rewind(),
            Act::Loop => {
                self.looping = !self.looping;
                player.set_loop(self.looping);
            }
            Act::Forward => player.step(true),
            Act::Back => player.step(false),
            Act::KeysOff => self.keys_off = !self.keys_off,
            Act::ListObjects => acts.push(TestAct::List(player.list_objects())),
            Act::ListVariables => acts.push(TestAct::List(player.list_variables())),
            Act::Output => acts.push(TestAct::ShowOutput),
            Act::Controller => acts.push(TestAct::Controller),
            Act::Document => acts.push(TestAct::Document),
            Act::Close | Act::App(_) => {}
        }
    }

    /// View ▸ Simulate Download: lets the player have what has arrived by now.
    fn tick_download(&mut self, ctx: &egui::Context) {
        let (Some((start, done)), Some(stats)) = (&mut self.simulate, &self.stats) else {
            return;
        };
        if *done {
            return;
        }
        let bytes = (ctx.input(|i| i.time) - *start) * f64::from(self.settings.rate());
        if bytes >= stats.file_len as f64 {
            *done = true;
            self.view.player.set_byte_cap(None);
        } else {
            self.view
                .player
                .set_byte_cap(Some(stats.data_arrived(bytes)));
            ctx.request_repaint();
        }
    }

    /// The bytes that have arrived in a simulated download, when one is going on.
    fn arrived(&self, ctx: &egui::Context) -> Option<f64> {
        let (start, done) = self.simulate?;
        let stats = self.stats.as_ref()?;
        if done {
            return None;
        }
        let bytes = (ctx.input(|i| i.time) - start) * f64::from(self.settings.rate());
        Some(bytes.min(stats.file_len as f64))
    }

    /// View ▸ Bandwidth Profiler: the movie's figures on the left, its frames' sizes on the right
    /// (legacy 5.5's layout).
    fn profiler(&mut self, ui: &mut egui::Ui, frames: &ide_player::Frames) {
        let Some(stats) = self.stats.clone() else {
            ui.label("Not a SWF.");
            return;
        };
        let rate = self.settings.rate();
        let fps = stats.frame_rate.max(0.01);
        let per_frame = (f64::from(rate) / fps).floor();
        let arrived = self.arrived(ui.ctx());
        ui.horizontal_top(|ui| {
            let height = ui.available_height();
            let (column, _) =
                ui.allocate_exact_size(egui::vec2(196.0, height), egui::Sense::hover());
            let mut info = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(column)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            {
                let ui = &mut info;
                egui::ScrollArea::vertical()
                    .id_salt("test_movie_profiler_info")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let small = |t: &str| egui::RichText::new(t).size(11.0);
                        let heading = |ui: &mut egui::Ui, t: &str| {
                            let (r, _) = ui
                                .allocate_exact_size(egui::vec2(184.0, 15.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 0.0, crate::theme::gray(220));
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                t,
                                egui::FontId::proportional(11.0),
                                ui.visuals().text_color(),
                            );
                        };
                        let row = |ui: &mut egui::Ui, k: &str, v: String| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.add_sized(
                                    [64.0, 14.0],
                                    egui::Label::new(small(k)).halign(egui::Align::Max),
                                );
                                ui.label(small(&v));
                            });
                        };
                        let n = stats.frame_ends.len() as u64;
                        let preload = stats.preload_frames(per_frame);
                        heading(ui, "Movie:");
                        row(
                            ui,
                            "Dim:",
                            format!("{} X {} pixels", stats.width, stats.height),
                        );
                        row(ui, "Fr rate:", format!("{fps:.1} fr/sec"));
                        row(
                            ui,
                            "Size:",
                            format!("{} KB ({} B)", kb(stats.file_len), stats.file_len),
                        );
                        row(ui, "Duration:", format!("{n} fr ({:.1} s)", n as f64 / fps));
                        row(
                            ui,
                            "Preload:",
                            format!("{preload} fr ({:.1} s)", preload as f64 / fps),
                        );
                        heading(ui, "Settings:");
                        row(ui, "Bandwidth:", format!("{rate} B/s ({per_frame} B/fr)"));
                        heading(ui, "State:");
                        let current = usize::from(frames.current.max(1)) - 1;
                        let size = stats.frame_size(current);
                        row(ui, "Frame:", frames.current.max(1).to_string());
                        row(ui, "", format!("{} KB ({size} B)", kb(size)));
                        if let Some(bytes) = arrived {
                            row(
                                ui,
                                "Loaded:",
                                format!(
                                    "{:.1} % ({} frames)",
                                    100.0 * bytes / stats.file_len.max(1) as f64,
                                    frames.loaded
                                ),
                            );
                        }
                    });
            }
            ui.separator();
            self.graph(ui, &stats, frames, per_frame, arrived.is_some());
        });
    }

    /// The profiler's ruler and graph: a bar a frame on a scale doubling every row, the
    /// download's bytes a frame as a red line; the ruler marks the playhead and, while a
    /// download is simulated, the frames loaded.
    fn graph(
        &self,
        ui: &mut egui::Ui,
        stats: &SwfStats,
        frames: &ide_player::Frames,
        per_frame: f64,
        loading: bool,
    ) {
        let n = stats.frame_ends.len();
        let label_w = 36.0;
        let step = 8.0;
        let width = (label_w + step * (n as f32 + 2.0)).max(ui.available_width());
        egui::ScrollArea::horizontal()
            .id_salt("test_movie_profiler_graph")
            .show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(width, ui.available_height()),
                    egui::Sense::hover(),
                );
                let p = ui.painter_at(rect);
                let ink = ui.visuals().text_color();
                let font = egui::FontId::proportional(10.0);
                let x0 = rect.left() + label_w;
                let x_of = |i: usize| x0 + 3.0 + step * i as f32;
                // Ruler.
                let ruler = egui::Rect::from_min_size(rect.min, egui::vec2(width, 16.0));
                p.rect_filled(ruler, 0.0, egui::Color32::WHITE);
                p.rect_stroke(
                    ruler,
                    0.0,
                    egui::Stroke::new(1.0, ink),
                    egui::StrokeKind::Inside,
                );
                if loading {
                    let loaded = usize::from(frames.loaded);
                    if loaded > 0 {
                        p.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(x0, ruler.top() + 4.0),
                                egui::pos2(x0 + step * loaded as f32, ruler.bottom() - 2.0),
                            ),
                            0.0,
                            egui::Color32::from_rgb(0, 128, 0),
                        );
                    }
                }
                for i in 0..n {
                    let x = x_of(i);
                    let f = i + 1;
                    if f % 10 == 0 {
                        p.text(
                            egui::pos2(x - 2.0, ruler.bottom() - 2.0),
                            egui::Align2::LEFT_BOTTOM,
                            f.to_string(),
                            font.clone(),
                            ink,
                        );
                    } else if f % 5 == 0 {
                        p.line_segment(
                            [
                                egui::pos2(x, ruler.bottom() - 6.0),
                                egui::pos2(x, ruler.bottom() - 2.0),
                            ],
                            egui::Stroke::new(1.0, ink),
                        );
                    } else {
                        p.circle_filled(egui::pos2(x, ruler.bottom() - 3.0), 0.6, ink);
                    }
                }
                let head = x_of(usize::from(frames.current.max(1)) - 1);
                p.add(egui::Shape::convex_polygon(
                    vec![
                        egui::pos2(head - 4.0, ruler.top() + 1.0),
                        egui::pos2(head + 4.0, ruler.top() + 1.0),
                        egui::pos2(head, ruler.top() + 6.0),
                    ],
                    egui::Color32::WHITE,
                    egui::Stroke::new(1.0, ink),
                ));
                // Graph.
                let g = egui::Rect::from_min_max(
                    egui::pos2(rect.left(), ruler.bottom() + 6.0),
                    rect.max,
                );
                let row = 15.0;
                let top = g.top() + 8.0;
                let y_kb = top + row * 6.0; // 1 KB, six doublings under 64 KB
                let bottom = (y_kb + row * 4.0).min(g.bottom() - 2.0);
                let y_of = |b: f64| {
                    if b <= 0.0 {
                        return bottom;
                    }
                    (y_kb - row * (b / 1024.0).log2() as f32).clamp(top, bottom)
                };
                let line_end = x_of(n) + step;
                for (k, label) in ["64 KB", "32 KB", "16 KB", "8 KB", "4 KB", "2 KB", "1 KB"]
                    .into_iter()
                    .enumerate()
                {
                    let y = top + row * k as f32;
                    p.text(
                        egui::pos2(x0 - 3.0, y),
                        egui::Align2::RIGHT_CENTER,
                        label,
                        font.clone(),
                        ink,
                    );
                    p.line_segment(
                        [egui::pos2(x0, y), egui::pos2(line_end, y)],
                        egui::Stroke::new(1.0, egui::Color32::from_rgb(0, 0, 255)),
                    );
                }
                // The download's bytes a frame: one row under 1 KB when less (as legacy 5.5 draws
                // 56K's 200 B), else where its size falls.
                let y = if per_frame < 1024.0 {
                    y_kb + row
                } else {
                    y_of(per_frame)
                };
                p.text(
                    egui::pos2(x0 - 3.0, y),
                    egui::Align2::RIGHT_CENTER,
                    if per_frame < 1024.0 {
                        format!("{per_frame} B")
                    } else {
                        format!("{} KB", per_frame as u64 / 1024)
                    },
                    font.clone(),
                    ink,
                );
                p.line_segment(
                    [egui::pos2(x0, y), egui::pos2(line_end, y)],
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(255, 0, 0)),
                );
                // Bars: light grey frame by frame; the streaming graph alternates light and
                // dark grey from frame to frame.
                for i in 0..n {
                    let size = stats.frame_size(i) as f64;
                    let x = x_of(i);
                    let bar = egui::Rect::from_min_max(
                        egui::pos2(x - 2.5, y_of(size)),
                        egui::pos2(x + 3.5, bottom),
                    );
                    if bar.height() < 0.5 {
                        continue;
                    }
                    let fill = if !self.settings.frame_by_frame && i % 2 == 1 {
                        crate::theme::gray(110)
                    } else {
                        crate::theme::gray(200)
                    };
                    p.rect_filled(bar, 0.0, fill);
                    p.rect_stroke(
                        bar,
                        0.0,
                        egui::Stroke::new(1.0, ink),
                        egui::StrokeKind::Inside,
                    );
                }
                p.line_segment(
                    [egui::pos2(x0, bottom), egui::pos2(rect.right(), bottom)],
                    egui::Stroke::new(1.0, ink),
                );
                p.line_segment(
                    [egui::pos2(x0, top - 4.0), egui::pos2(x0, bottom)],
                    egui::Stroke::new(1.0, ink),
                );
            });
    }

    /// View ▸ Download Settings ▸ Customize…: legacy 5.5's Custom Download Settings dialog.
    fn customize_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = &mut self.customize else { return };
        let mut done = None;
        egui::Window::new("Custom Download Settings")
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Grid::new("custom_downloads").show(ui, |ui| {
                        ui.label("Menu text:");
                        ui.label("Bit rate:");
                        ui.end_row();
                        for (name, rate) in &mut c.rows {
                            ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(rate).desired_width(56.0));
                                ui.label("bytes/s");
                            });
                            ui.end_row();
                        }
                    });
                    ui.vertical(|ui| {
                        if ui
                            .add_sized([70.0, 20.0], egui::Button::new("OK"))
                            .ok_clicked()
                        {
                            done = Some(true);
                        }
                        if ui
                            .add_sized([70.0, 20.0], egui::Button::new("Cancel"))
                            .cancel_clicked()
                        {
                            done = Some(false);
                        }
                        if ui
                            .add_sized([70.0, 20.0], egui::Button::new("Reset"))
                            .clicked()
                        {
                            c.rows = DOWNLOADS
                                .iter()
                                .map(|(n, r)| ((*n).to_owned(), r.to_string()))
                                .collect();
                        }
                    });
                });
            });
        match done {
            Some(true) => {
                for (i, (name, rate)) in c.rows.iter().enumerate() {
                    if let Some(d) = self.settings.downloads.get_mut(i) {
                        d.0 = name.clone();
                        if let Ok(r) = rate.trim().parse::<u32>()
                            && r > 0
                        {
                            d.1 = r;
                        }
                    }
                }
                self.settings.save();
                self.customize = None;
            }
            Some(false) => self.customize = None,
            None => {}
        }
    }

    /// Lets go of the texture egui knew (the player owns the texture itself).
    pub fn close(&mut self, rs: &RenderState) {
        self.view.close(rs);
    }
}

impl<P: TestPlayer> PlayerView<P> {
    pub fn new(player: P) -> Self {
        Self {
            player,
            image: None,
            last: None,
            hovered: false,
            focused: false,
            takes_keys: true,
            zoom: 1.0,
            center: egui::vec2(0.5, 0.5),
            menu_on_secondary: false,
            paused: false,
            redraw: None,
            drawn_size: (0, 0),
        }
    }

    /// The largest magnification whose texture stays within `max_px` physical pixels for a
    /// movie area of `size` logical pixels.
    pub fn max_zoom(size: egui::Vec2, ppp: f32, max_px: f32) -> f32 {
        let mut z = 1.0;
        while size.max_elem() * ppp * z * 2.0 <= max_px {
            z *= 2.0;
        }
        z
    }

    /// The movie, filling `ui`, and its input. `embedded`: inside the app's own window, so
    /// keys go to the movie only while it has focus. Returns the movie area's response.
    pub fn show(&mut self, ui: &mut egui::Ui, rs: &RenderState, embedded: bool) -> egui::Response {
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let size = if embedded {
            ui.available_size().max(egui::vec2(32.0, 32.0))
        } else {
            ui.available_size()
        };
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        // Zoomed in, the movie is drawn larger and the part around `center` shown; a middle
        // or Space drag moves the part shown.
        self.zoom = self
            .zoom
            .clamp(1.0, Self::max_zoom(rect.size(), ppp, 8192.0));
        let zoom = self.zoom;
        let panning = response.dragged_by(egui::PointerButton::Middle)
            || (response.dragged() && ctx.input(|i| i.key_down(egui::Key::Space)));
        if panning && zoom > 1.0 {
            self.center -= response.drag_delta() / (rect.size() * zoom);
        }
        let half = 0.5 / zoom;
        self.center = egui::vec2(
            self.center.x.clamp(half, 1.0 - half),
            self.center.y.clamp(half, 1.0 - half),
        );
        let uv_min = egui::pos2(self.center.x - half, self.center.y - half);
        let offset = egui::vec2(uv_min.x, uv_min.y) * rect.size() * zoom;
        let px = (
            (rect.width() * zoom * ppp).round().max(1.0) as u32,
            (rect.height() * zoom * ppp).round().max(1.0) as u32,
        );
        self.player.resize(px.0, px.1, f64::from(ppp));

        // Input, relative to the movie's top left. It has the keys from the start (`takes_keys`),
        // and when nothing else in its window does.
        let free = !embedded && ctx.memory(|m| m.focused().is_none());
        if response.clicked()
            || response.drag_started()
            || std::mem::take(&mut self.takes_keys)
            || free
        {
            response.request_focus();
        }
        let keys = response.has_focus();
        if keys {
            // Arrows and Tab go to the movie, not to egui's focus moving (nor Space to a menu
            // the focus moved to).
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }
        let focused = ctx.input(|i| i.focused) && keys;
        if focused != self.focused {
            self.focused = focused;
            self.player.focus(focused);
        }
        let hovered = response.hovered() || response.dragged();
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            let moved = |pos: egui::Pos2| (pos - rect.min + offset).to_pos2();
            match e {
                egui::Event::PointerMoved(pos) if hovered && !panning => {
                    self.player.input(&egui::Event::PointerMoved(moved(pos)));
                }
                egui::Event::PointerButton { button, .. }
                    if (self.menu_on_secondary && button == egui::PointerButton::Secondary)
                        || button == egui::PointerButton::Middle => {}
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                } if (hovered || !pressed) && !panning => {
                    self.player.input(&egui::Event::PointerButton {
                        pos: moved(pos),
                        button,
                        pressed,
                        modifiers,
                    });
                }
                egui::Event::MouseWheel { .. } if hovered => self.player.input(&e),
                egui::Event::Key { .. }
                | egui::Event::Text(_)
                | egui::Event::Paste(_)
                | egui::Event::Ime(_)
                | egui::Event::Copy
                | egui::Event::Cut
                    if keys =>
                {
                    self.player.input(&e);
                }
                _ => {}
            }
        }
        if self.hovered && !hovered {
            self.player.pointer_left();
        }
        self.hovered = hovered;
        // The movie's pointer (hand over buttons, I-beam over text, hidden by Mouse.hide).
        if hovered && !panning {
            ctx.set_cursor_icon(self.player.cursor());
        }

        // A text field being typed in: an input method's candidates go below it.
        if focused
            && let Some(t) = self.player.text_field()
            && !t.password
        {
            let area = t.area.translate(rect.min - offset - egui::Pos2::ZERO);
            ctx.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    purpose: egui::IMEPurpose::Normal,
                    rect: area,
                    cursor_rect: area,
                    should_interrupt_composition: false,
                });
            });
        }

        // Time: frames and timers that are due.
        let now = ctx.input(|i| i.time);
        let dt = self.last.map_or(0.0, |t| (now - t).clamp(0.0, 0.25));
        self.last = Some(now);
        if !self.paused {
            self.player.tick(dt);
        }
        self.player.render();
        // Show Redraw Regions: what changed since the last frame; a new size (or zoom)
        // draws everything again, which clears the outlines.
        if let Some(r) = &mut self.redraw {
            if px != self.drawn_size {
                r.reset();
            }
            let drawn = self.player.drawn();
            r.frame(&drawn);
        }
        self.drawn_size = px;

        // The texture, (re-)registered with egui when the player replaced it.
        let texture = self.player.texture().clone();
        // Plain (not sRGB) view: the player's pixels are already gamma encoded, and egui
        // blends in gamma space.
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let id = {
            let mut r = rs.renderer.write();
            match &mut self.image {
                Some((id, t)) if *t == texture => *id,
                Some((id, t)) => {
                    r.update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        &view,
                        wgpu::FilterMode::Linear,
                        *id,
                    );
                    *t = texture;
                    *id
                }
                None => {
                    let id = r.register_native_texture(&rs.device, &view, wgpu::FilterMode::Linear);
                    self.image = Some((id, texture));
                    id
                }
            }
        };
        ui.painter().image(
            id,
            rect,
            egui::Rect::from_min_max(uv_min, uv_min + egui::vec2(2.0 * half, 2.0 * half)),
            egui::Color32::WHITE,
        );
        // The outlines, 1 physical pixel of pure red each.
        if let Some(r) = &self.redraw {
            let painter = ui.painter().with_clip_rect(rect);
            let at = |x: i32, y: i32| rect.min - offset + egui::vec2(x as f32, y as f32) / ppp;
            for l in r.lines() {
                painter.rect_filled(
                    egui::Rect::from_min_max(at(l.x0, l.y0), at(l.x1, l.y1)),
                    0.0,
                    egui::Color32::from_rgb(255, 0, 0),
                );
            }
        }
        self.held_note(&ctx, rect);
        response
    }

    /// Over the movie while a script keeps it from going on: what is the matter, and a way to
    /// end it.
    fn held_note(&mut self, ctx: &egui::Context, rect: egui::Rect) {
        let long = (self.player.held()).is_some_and(|t| t.as_secs_f32() > 2.0);
        let ended = self.player.ended();
        if !long && !ended {
            return;
        }
        egui::Area::new(egui::Id::new("test-movie-held"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.left_top() + egui::vec2(8.0, 8.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width((rect.width() - 32.0).clamp(120.0, 320.0));
                    if ended {
                        ui.label("The movie ended because of an error in the player.");
                        return;
                    }
                    ui.label("A script in this movie is running for a long time.");
                    if ui.button("Stop Scripts").clicked() {
                        self.player.stop_scripts();
                    }
                });
            });
    }

    /// Lets go of the texture egui knew (the player owns the texture itself).
    pub fn close(&mut self, rs: &RenderState) {
        if let Some((id, _)) = self.image.take() {
            rs.renderer.write().free_texture(&id);
        }
    }
}
