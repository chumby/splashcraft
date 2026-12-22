//! The Ruffle backend: `ruffle_core` drawing through `ruffle_render_wgpu` into a texture on
//! the app's device.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use ruffle_core::events::{
    ImeEvent, ImeNotification, ImePurpose, MouseButton, MouseWheelDelta, PlayerNotification,
};
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{FloatDuration, Player, PlayerBuilder, PlayerEvent, ViewportDimensions};
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::descriptors::Descriptors;
use ruffle_render_wgpu::target::{RenderTarget, RenderTargetFrame};
use ruffle_render_wgpu::wgpu;

use std::path::Path;

use ruffle_core::backend::navigator::NullExecutor;

use ruffle_core::backend::ui::MouseCursor;

use crate::navigator::{Navigation, Navigations, Navigator};
use crate::ui::{DeviceFonts, Ui, UiState};
use crate::{Gpu, TestPlayer, keys};

/// The format Ruffle draws in; the app samples it through an sRGB view, since Ruffle's
/// colours are sRGB-encoded.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A texture Ruffle draws into, which the app shows.
#[derive(Debug)]
struct Target {
    texture: wgpu::Texture,
}

impl Target {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let max = device.limits().max_texture_dimension_2d;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Test Movie"),
            size: wgpu::Extent3d {
                width: width.clamp(1, max),
                height: height.clamp(1, max),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        });
        Self { texture }
    }
}

#[derive(Debug)]
struct Frame(wgpu::TextureView);

impl RenderTargetFrame for Frame {
    fn into_view(self) -> wgpu::TextureView {
        self.0
    }

    fn view(&self) -> &wgpu::TextureView {
        &self.0
    }
}

impl RenderTarget for Target {
    type Frame = Frame;

    fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        *self = Target::new(device, width, height);
    }

    fn format(&self) -> wgpu::TextureFormat {
        FORMAT
    }

    fn width(&self) -> u32 {
        self.texture.width()
    }

    fn height(&self) -> u32 {
        self.texture.height()
    }

    fn get_next_texture(&mut self) -> Option<Frame> {
        Some(Frame(self.texture.create_view(&Default::default())))
    }

    fn submit<I: IntoIterator<Item = wgpu::CommandBuffer>>(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        command_buffers: I,
        _frame: Frame,
    ) -> wgpu::SubmissionIndex {
        queue.submit(command_buffers)
    }
}

/// `trace()` output, kept for the app.
struct Log(Arc<Mutex<String>>);

impl ruffle_core::backend::log::LogBackend for Log {
    fn avm_trace(&self, message: &str) {
        let Ok(mut out) = self.0.lock() else { return };
        out.push_str(message);
        out.push('\n');
        crate::keep_latest(&mut out);
    }

    fn avm_warning(&self, message: &str) {
        log::warn!(target: "test_movie", "{message}");
    }
}

/// What a Window SWF panel's `adobe.utils.MMExecute` runs its JSFL with: the script in, its
/// result (`String(value)`) out.
pub type MmExecute = Rc<dyn Fn(&str) -> String>;

/// A Window SWF panel's host, as legacy 5.5's authoring environment is: `MMExecute` runs JSFL, and
/// the callbacks it registers (`ExternalInterface.addCallback`) are noted for `call`.
struct PanelHost {
    mm_execute: MmExecute,
    callbacks: Rc<RefCell<std::collections::BTreeSet<String>>>,
}

impl ruffle_core::external::ExternalInterfaceProvider for PanelHost {
    fn call_method(
        &self,
        _context: &mut ruffle_core::context::UpdateContext<'_>,
        _name: &str,
        _args: &[ruffle_core::external::Value],
    ) -> ruffle_core::external::Value {
        ruffle_core::external::Value::Null
    }

    fn on_callback_available(&self, name: &str) {
        self.callbacks.borrow_mut().insert(name.to_owned());
    }

    fn get_id(&self) -> Option<String> {
        None
    }

    fn mm_execute(
        &self,
        _context: &mut ruffle_core::context::UpdateContext<'_>,
        script: &str,
    ) -> Option<String> {
        Some((self.mm_execute)(script))
    }
}

fn to_external(v: &serde_json::Value) -> ruffle_core::external::Value {
    use ruffle_core::external::Value as E;
    match v {
        serde_json::Value::Null => E::Null,
        serde_json::Value::Bool(b) => E::Bool(*b),
        serde_json::Value::Number(n) => E::Number(n.as_f64().unwrap_or(0.0)),
        serde_json::Value::String(s) => E::String(s.clone()),
        serde_json::Value::Array(a) => E::List(a.iter().map(to_external).collect()),
        serde_json::Value::Object(o) => {
            E::Object(o.iter().map(|(k, v)| (k.clone(), to_external(v))).collect())
        }
    }
}

fn from_external(v: ruffle_core::external::Value) -> serde_json::Value {
    use ruffle_core::external::Value as E;
    match v {
        E::Undefined | E::Null => serde_json::Value::Null,
        E::Bool(b) => b.into(),
        E::Number(n) => serde_json::Number::from_f64(n).map_or(serde_json::Value::Null, Into::into),
        E::String(s) => s.into(),
        E::List(l) => l.into_iter().map(from_external).collect(),
        E::Object(o) => {
            serde_json::Value::Object(o.into_iter().map(|(k, v)| (k, from_external(v))).collect())
        }
    }
}

/// [`RufflePlayer::call`] on a player and the callbacks it registered.
fn call_panel(
    player: &Mutex<Player>,
    callbacks: &std::collections::BTreeSet<String>,
    name: &str,
    args: &[serde_json::Value],
) -> Option<serde_json::Value> {
    if !callbacks.contains(name) {
        return None;
    }
    let mut p = player.try_lock().ok()?;
    match p.call_internal_interface(name, args.iter().map(to_external)) {
        ruffle_core::external::Value::Undefined => None,
        v => Some(from_external(v)),
    }
}

/// A SWF played by Ruffle.
pub struct RufflePlayer {
    player: Arc<Mutex<Player>>,
    output: Arc<Mutex<String>>,
    /// The texture last drawn into (replaced on resize).
    texture: wgpu::Texture,
    /// Physical pixels per logical one.
    scale: f64,
    /// Shift, Control and Alt as last seen, to send their key events.
    modifiers: [bool; 3],
    /// A Window SWF panel's callbacks (`ExternalInterface.addCallback`).
    callbacks: Rc<RefCell<std::collections::BTreeSet<String>>>,
    /// Runs the navigator's loads, after each tick.
    executor: NullExecutor,
    /// Pages the movie asked to open (`getURL`, `navigateToURL`).
    navigations: Navigations,
    /// The cursor and clipboard as the movie set them.
    ui: Rc<RefCell<UiState>>,
    /// The player's word on text fields taking the focus, and what it last came to.
    notes: async_channel::Receiver<PlayerNotification>,
    text_field: Option<TextField>,
}

/// A text field of the movie with the focus, for an input method.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextField {
    pub password: bool,
    /// Where it is on the movie, in logical pixels.
    pub area: egui::Rect,
}

/// The movie's URL: a `file:` URL of `name` in `folder`, else of `name` at the root.
fn movie_url(name: &str, folder: Option<&Path>) -> String {
    #[cfg(not(target_family = "wasm"))]
    if let Some(u) = folder.and_then(|f| url::Url::from_file_path(f.join(name)).ok()) {
        return u.into();
    }
    #[cfg(target_family = "wasm")]
    let _ = folder;
    url::Url::parse("file:///")
        .and_then(|base| base.join(name))
        .map_or_else(|_| format!("file:///{name}"), String::from)
}

impl std::fmt::Debug for RufflePlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RufflePlayer").finish_non_exhaustive()
    }
}

impl RufflePlayer {
    /// A player for `swf` (named `name`, e.g. `Untitled-1.swf`), showing it in an area of
    /// `width` × `height` physical pixels with `scale` physical pixels per logical one.
    /// `folder`: where the SWF is (or would be written); what it loads is read from there.
    pub fn new(
        gpu: &Gpu,
        swf: &[u8],
        name: &str,
        folder: Option<&Path>,
        fonts: Option<DeviceFonts>,
        size: (u32, u32),
        scale: f64,
    ) -> Result<Self, String> {
        Self::build(gpu, swf, name, folder, fonts, size, scale, None)
    }

    /// A Window SWF panel: as [`RufflePlayer::new`], its `MMExecute` calls run by
    /// `mm_execute` and its callbacks reachable through [`RufflePlayer::call`].
    #[allow(clippy::too_many_arguments)]
    pub fn new_panel(
        gpu: &Gpu,
        swf: &[u8],
        name: &str,
        folder: Option<&Path>,
        fonts: Option<DeviceFonts>,
        size: (u32, u32),
        scale: f64,
        mm_execute: MmExecute,
    ) -> Result<Self, String> {
        Self::build(gpu, swf, name, folder, fonts, size, scale, Some(mm_execute))
    }

    /// A panel's callback `name` (`ExternalInterface.addCallback`) called with `args`; its
    /// result, `None` when it has no such callback, returned nothing, or the panel is busy
    /// (this call came from its own `MMExecute`).
    pub fn call(&mut self, name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
        call_panel(&self.player, &self.callbacks.borrow(), name, args)
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        gpu: &Gpu,
        swf: &[u8],
        name: &str,
        folder: Option<&Path>,
        fonts: Option<DeviceFonts>,
        (width, height): (u32, u32),
        scale: f64,
        mm_execute: Option<MmExecute>,
    ) -> Result<Self, String> {
        let url = movie_url(name, folder);
        // The authoring player trusts local movies: files and the network both
        // (`Security.sandboxType` is "localTrusted").
        ruffle_core::sandbox::set_local_trusted(true);
        let storage = crate::storage::backend(&url);
        let movie = SwfMovieData::from_data(swf, url, None, None).map_err(|e| e.to_string())?;
        let descriptors = Arc::new(Descriptors::new(
            gpu.instance.clone(),
            gpu.adapter.clone(),
            gpu.device.clone(),
            gpu.queue.clone(),
        ));
        let target = Target::new(&gpu.device, width, height);
        let texture = target.texture.clone();
        let renderer = WgpuRenderBackend::new(descriptors, target).map_err(|e| e.to_string())?;
        let output = Arc::new(Mutex::new(String::new()));
        let mut builder = PlayerBuilder::new();
        match crate::audio::CpalAudio::new() {
            Ok(audio) => builder = builder.with_audio(audio),
            Err(e) => log::warn!(target: "test_movie", "no sound: {e}"),
        }
        let callbacks = Rc::new(RefCell::new(std::collections::BTreeSet::new()));
        // Test Movie runs as the authoring tool's debug player: uncaught errors, failed loads and
        // unhandled error events go to Output.
        if mm_execute.is_none() {
            builder = builder.with_player_mode(ruffle_core::PlayerMode::Debug);
        }
        if let Some(mm_execute) = mm_execute {
            builder = builder.with_external_interface(Box::new(PanelHost {
                mm_execute,
                callbacks: callbacks.clone(),
            }));
        }
        let executor = NullExecutor::new();
        let navigations = Navigations::default();
        let ui = Rc::new(RefCell::new(UiState::default()));
        let (notify, notes) = async_channel::unbounded();
        let player = builder
            .with_notification_sender(notify)
            .with_ui(Ui::new(ui.clone(), fonts))
            .with_navigator(Navigator::new(
                &executor,
                folder.map(Path::to_path_buf),
                navigations.clone(),
            ))
            .with_video(ruffle_video_software::backend::SoftwareVideoBackend::new())
            .with_renderer(renderer)
            .with_storage(storage)
            .with_log(Log(output.clone()))
            .with_movie(movie)
            .with_autoplay(true)
            .with_viewport_dimensions(width.max(1), height.max(1), scale)
            .build();
        // The device font names map to the system's faces (the app's font lookup knows
        // them by these names).
        if let Ok(mut p) = player.lock() {
            // Legacy 5.5's Test Movie has no full screen: displayState is null and setting it does
            // nothing.
            p.set_allow_fullscreen(false);
            use ruffle_core::font::DefaultFont as D;
            for (font, name) in [
                (D::Sans, "_sans"),
                (D::Serif, "_serif"),
                (D::Typewriter, "_typewriter"),
            ] {
                p.set_default_font(font, vec![name.to_owned()]);
            }
        }
        // Building sets the viewport, which may have replaced the target's texture.
        let texture = player
            .lock()
            .ok()
            .and_then(|p| {
                <dyn std::any::Any>::downcast_ref::<WgpuRenderBackend<Target>>(p.renderer())
                    .map(|r| r.target().texture.clone())
            })
            .unwrap_or(texture);
        Ok(Self {
            player,
            output,
            texture,
            scale,
            modifiers: [false; 3],
            callbacks,
            executor,
            navigations,
            ui,
            notes,
            text_field: None,
        })
    }

    fn event(&mut self, event: PlayerEvent) {
        if let Ok(mut p) = self.player.lock() {
            p.handle_event(event);
        }
    }

    /// Where the traces go, for a window that doesn't wait for the movie.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn output_shared(&self) -> Arc<Mutex<String>> {
        self.output.clone()
    }

    /// The text field with the focus, while there is one.
    fn field(&mut self) -> Option<TextField> {
        while let Ok(PlayerNotification::ImeNotification(n)) = self.notes.try_recv() {
            let (password, a) = match n {
                ImeNotification::ImeReady {
                    purpose,
                    cursor_area,
                } => (matches!(purpose, ImePurpose::Password), cursor_area),
                ImeNotification::ImeCursorAreaUpdated(a) => {
                    (self.text_field.is_some_and(|t| t.password), a)
                }
                ImeNotification::ImePurposeUpdated(p) => {
                    if let Some(t) = &mut self.text_field {
                        t.password = matches!(p, ImePurpose::Password);
                    }
                    continue;
                }
                ImeNotification::ImeNotReady => {
                    self.text_field = None;
                    continue;
                }
            };
            let r = [a.x, a.y, a.width, a.height];
            let Some(r) = self.with(|p| p.splashcraft_stage_to_viewport(r)) else {
                continue;
            };
            let [x, y, w, h] = r.map(|v| (v / self.scale) as f32);
            self.text_field = Some(TextField {
                password,
                area: egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h)),
            });
        }
        self.text_field
    }

    fn point(&self, pos: egui::Pos2) -> (f64, f64) {
        (f64::from(pos.x) * self.scale, f64::from(pos.y) * self.scale)
    }

    /// Key events for Shift, Control and Alt changing.
    fn modifiers(&mut self, m: egui::Modifiers) {
        for (i, down) in [m.shift, m.ctrl, m.alt].into_iter().enumerate() {
            if self.modifiers[i] != down {
                self.modifiers[i] = down;
                let key = keys::modifier(i);
                self.event(if down {
                    PlayerEvent::KeyDown { key }
                } else {
                    PlayerEvent::KeyUp { key }
                });
            }
        }
    }
}

/// Test Movie window's controls (legacy 5.5's View, Control and Debug menus).
impl RufflePlayer {
    fn with<R>(&self, f: impl FnOnce(&mut Player) -> R) -> Option<R> {
        self.player.lock().ok().map(|mut p| f(&mut p))
    }

    /// The root timeline's frames, once the movie has started.
    pub fn frames(&self) -> Option<ruffle_core::SplashCraftFrames> {
        self.with(|p| p.splashcraft_frames()).flatten()
    }

    /// Plays or stops the root timeline.
    pub fn set_playing(&mut self, play: bool) {
        self.with(|p| p.splashcraft_play(play));
    }

    /// Frame 1, stopped.
    pub fn rewind(&mut self) {
        self.with(|p| p.splashcraft_rewind());
    }

    /// One frame on or back, stopped.
    pub fn step(&mut self, forward: bool) {
        self.with(|p| p.splashcraft_step(forward));
    }

    /// Whether the root timeline loops at its end (Control ▸ Loop).
    pub fn set_loop(&mut self, on: bool) {
        self.with(|p| p.splashcraft_set_loop(on));
    }

    /// A simulated download: only the SWF's data up to `cap` (an offset after its header)
    /// has arrived; `None` when all of it has.
    pub fn set_byte_cap(&mut self, cap: Option<u64>) {
        self.with(|p| p.splashcraft_set_byte_cap(cap));
    }

    /// View ▸ Quality: 0 Low, 1 Medium, 2 High.
    pub fn quality(&self) -> u8 {
        use ruffle_core::StageQuality as Q;
        match self.with(|p| p.quality()) {
            Some(Q::Low) => 0,
            Some(Q::Medium) => 1,
            _ => 2,
        }
    }

    /// Sets View ▸ Quality (0 Low, 1 Medium, 2 High).
    pub fn set_quality(&mut self, q: u8) {
        use ruffle_core::StageQuality as Q;
        let q = match q {
            0 => Q::Low,
            1 => Q::Medium,
            _ => Q::High,
        };
        self.with(|p| p.set_quality(q));
    }

    /// The movie's right-click menu where the pointer is (the movie's `menuSelect` runs):
    /// its own items, a text field's, and the player's built-in sections allowed.
    pub fn context_menu(&mut self) -> crate::MovieMenu {
        let Ok(mut p) = self.player.lock() else {
            return crate::MovieMenu::default();
        };
        let m = p.splashcraft_context_menu();
        crate::MovieMenu {
            items: m
                .items
                .iter()
                .zip(&m.kinds)
                .map(|(i, k)| crate::MovieMenuItem {
                    caption: i.caption.clone(),
                    enabled: i.enabled,
                    separator_before: i.separator_before,
                    kind: match k {
                        ruffle_core::context_menu::SplashCraftMenuKind::Custom => {
                            crate::MenuKind::Custom
                        }
                        ruffle_core::context_menu::SplashCraftMenuKind::Text => {
                            crate::MenuKind::Text
                        }
                        ruffle_core::context_menu::SplashCraftMenuKind::BuiltIn => {
                            crate::MenuKind::BuiltIn
                        }
                    },
                })
                .collect(),
            builtins: m.builtins.map(|b| crate::BuiltIns {
                zoom: b.zoom,
                quality: b.quality,
                play: b.play,
                loop_: b.loop_,
                rewind: b.rewind,
                forward_and_back: b.forward_and_back,
                print: b.print,
            }),
        }
    }

    /// Runs item `index` of the last [`RufflePlayer::context_menu`] (a custom item's
    /// `menuItemSelect`, a text field's Cut, Copy...).
    pub fn menu_item(&mut self, index: usize) {
        if let Ok(mut p) = self.player.lock() {
            p.run_context_menu_callback(index);
        }
    }

    /// Debug ▸ List Objects's text.
    pub fn list_objects(&mut self) -> String {
        self.with(|p| p.splashcraft_list_objects())
            .unwrap_or_default()
    }

    /// Debug ▸ List Variables's text.
    pub fn list_variables(&mut self) -> String {
        self.with(|p| p.splashcraft_list_variables())
            .unwrap_or_default()
    }

    /// Text the movie copied since last asked, for the system clipboard.
    pub fn take_copied(&mut self) -> Option<String> {
        self.ui.borrow_mut().copied.take()
    }

    /// The file dialog the movie asked for (`FileReference`), once: show it and answer with
    /// [`RufflePlayer::answer_file`].
    pub fn take_file_request(&mut self) -> Option<crate::FileRequest> {
        self.ui.borrow_mut().file_request.take()
    }

    /// The files chosen in the movie's file dialog (none: cancelled).
    pub fn answer_file(&mut self, files: Vec<std::path::PathBuf>) {
        if let Some(tx) = self.ui.borrow_mut().file_reply.take() {
            let _ = tx.try_send(files);
        }
    }

    /// Pages the movie asked to open since last asked (`getURL`, `navigateToURL`).
    pub fn take_navigations(&mut self) -> Vec<Navigation> {
        std::mem::take(&mut *self.navigations.borrow_mut())
    }
}

impl TestPlayer for RufflePlayer {
    fn tick(&mut self, dt: f64) {
        if let Ok(mut p) = self.player.lock() {
            p.tick(FloatDuration::from_secs(dt));
        }
        // Loads lock the player themselves.
        self.executor.run();
    }

    fn time_to_next_tick(&self) -> f64 {
        let Ok(p) = self.player.lock() else {
            return 1.0;
        };
        let frame = p.time_til_next_frame().as_secs_f64();
        p.time_til_next_timer()
            .map_or(frame, |ms| frame.min(ms / 1000.0))
            .max(0.0)
    }

    fn resize(&mut self, width: u32, height: u32, scale: f64) {
        self.scale = scale;
        let Ok(mut p) = self.player.lock() else {
            return;
        };
        let dims = ViewportDimensions {
            width: width.max(1),
            height: height.max(1),
            scale_factor: scale,
        };
        let old = p.renderer().viewport_dimensions();
        if (old.width, old.height, old.scale_factor) == (dims.width, dims.height, scale) {
            return;
        }
        p.set_viewport_dimensions(dims);
        if let Some(r) =
            <dyn std::any::Any>::downcast_ref::<WgpuRenderBackend<Target>>(p.renderer())
        {
            self.texture = r.target().texture.clone();
        }
    }

    fn render(&mut self) -> bool {
        let Ok(mut p) = self.player.lock() else {
            return false;
        };
        if !p.needs_render() {
            return false;
        }
        p.render();
        true
    }

    fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    fn input(&mut self, event: &egui::Event) {
        match event {
            egui::Event::PointerMoved(pos) => {
                let (x, y) = self.point(*pos);
                self.event(PlayerEvent::MouseMove { x, y });
            }
            egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            } => {
                self.modifiers(*modifiers);
                let (x, y) = self.point(*pos);
                let button = match button {
                    egui::PointerButton::Primary => MouseButton::Left,
                    egui::PointerButton::Secondary => MouseButton::Right,
                    egui::PointerButton::Middle => MouseButton::Middle,
                    _ => MouseButton::Unknown,
                };
                self.event(if *pressed {
                    PlayerEvent::MouseDown {
                        x,
                        y,
                        button,
                        index: None,
                    }
                } else {
                    PlayerEvent::MouseUp { x, y, button }
                });
            }
            egui::Event::MouseWheel {
                unit,
                delta,
                modifiers,
                ..
            } => {
                self.modifiers(*modifiers);
                let dy = f64::from(delta.y);
                let delta = match unit {
                    egui::MouseWheelUnit::Point => MouseWheelDelta::Pixels(dy * self.scale),
                    egui::MouseWheelUnit::Line => MouseWheelDelta::Lines(dy),
                    egui::MouseWheelUnit::Page => MouseWheelDelta::Lines(dy * 3.0),
                };
                self.event(PlayerEvent::MouseWheel { delta });
            }
            egui::Event::Key {
                key,
                pressed,
                modifiers,
                ..
            } => {
                self.modifiers(*modifiers);
                if let Some(desc) = keys::descriptor(*key, modifiers.shift) {
                    self.event(if *pressed {
                        PlayerEvent::KeyDown { key: desc }
                    } else {
                        PlayerEvent::KeyUp { key: desc }
                    });
                }
                if *pressed && let Some(code) = keys::text_control(*key, *modifiers) {
                    self.event(PlayerEvent::TextControl { code });
                }
            }
            egui::Event::Text(text) => {
                for codepoint in text.chars() {
                    self.event(PlayerEvent::TextInput { codepoint });
                }
            }
            egui::Event::Ime(egui::ImeEvent::Preedit {
                text,
                active_range_chars,
            }) => {
                let text = text.replace(['\r', '\n'], "");
                // (Ruffle counts bytes.)
                let at = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
                let caret = active_range_chars
                    .as_ref()
                    .map(|r| (at(r.start), at(r.end)));
                let e = ImeEvent::Preedit(text, caret);
                self.event(PlayerEvent::Ime(e));
            }
            egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                // What was being composed goes first.
                self.event(PlayerEvent::Ime(ImeEvent::Preedit(String::new(), None)));
                let text = text.chars().filter(|c| !c.is_control()).collect();
                self.event(PlayerEvent::Ime(ImeEvent::Commit(text)));
            }
            // egui hands over the clipboard only with a paste: the movie's Paste reads it
            // from the UI backend.
            egui::Event::Paste(text) => {
                self.ui.borrow_mut().clipboard.clone_from(text);
                self.event(PlayerEvent::TextControl {
                    code: ruffle_core::events::TextControlCode::Paste,
                });
            }
            egui::Event::Copy => self.event(PlayerEvent::TextControl {
                code: ruffle_core::events::TextControlCode::Copy,
            }),
            egui::Event::Cut => self.event(PlayerEvent::TextControl {
                code: ruffle_core::events::TextControlCode::Cut,
            }),
            _ => {}
        }
    }

    fn pointer_left(&mut self) {
        self.event(PlayerEvent::MouseLeave);
    }

    fn focus(&mut self, focused: bool) {
        self.event(if focused {
            PlayerEvent::FocusGained
        } else {
            PlayerEvent::FocusLost
        });
    }

    fn text_field(&mut self) -> Option<TextField> {
        self.field()
    }

    fn take_output(&mut self) -> String {
        self.output
            .lock()
            .map_or_else(|_| String::new(), |mut o| std::mem::take(&mut *o))
    }

    /// The pointer over the movie, as the movie sets it (hand over buttons, I-beam over
    /// text fields, hidden by `Mouse.hide()`).
    fn drawn(&mut self) -> Vec<crate::redraw::Drawn> {
        self.player
            .lock()
            .unwrap()
            .splashcraft_drawn()
            .into_iter()
            .map(|d| crate::redraw::Drawn {
                id: d.id,
                bounds: d.bounds,
                look: d.look,
            })
            .collect()
    }

    fn cursor(&self) -> egui::CursorIcon {
        let s = self.ui.borrow();
        if !s.mouse_visible {
            return egui::CursorIcon::None;
        }
        match s.cursor {
            MouseCursor::Arrow => egui::CursorIcon::Default,
            MouseCursor::Hand => egui::CursorIcon::PointingHand,
            MouseCursor::IBeam => egui::CursorIcon::Text,
            MouseCursor::Grab => egui::CursorIcon::Grab,
        }
    }
}
