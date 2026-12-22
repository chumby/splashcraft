//! Test Movie's player (PLAN §11): a published SWF played into a wgpu texture on the app's
//! own device, so the app shows it as an image, on the desktop and in the browser alike.
//!
//! [`TestPlayer`] is what the app uses; [`RufflePlayer`] is the backend for now. The CFL
//! player becomes a second backend when it is complete.

mod audio;
#[cfg(not(target_family = "wasm"))]
mod background;
#[cfg(all(test, not(target_family = "wasm")))]
mod background_tests;
mod keys;
pub mod mixer;
mod navigator;
#[cfg(not(target_family = "wasm"))]
mod net;
#[cfg(not(target_family = "wasm"))]
pub mod offscreen;
pub mod preview;
pub mod redraw;
mod ruffle;
pub mod storage;
mod ui;

/// The player Test Movie uses: on a thread of its own, but in the browser.
#[cfg(not(target_family = "wasm"))]
pub use background::MoviePlayer;
pub use navigator::Navigation;
#[cfg(target_family = "wasm")]
pub use ruffle::RufflePlayer as MoviePlayer;
pub use ruffle::{MmExecute, RufflePlayer, TextField};
/// The root timeline's frames as the player reports them.
pub use ruffle_core::SplashCraftFrames as Frames;
pub use ruffle_render_wgpu::wgpu;
pub use ui::{DeviceFont, DeviceFonts, FileRequest};

/// Of a movie's output, the latest: a script that traces without end would fill the memory.
pub fn keep_latest(out: &mut String) {
    const MOST: usize = 1 << 20;
    if out.len() > MOST {
        let half = out.len() - MOST / 2;
        let at = out.as_bytes()[half..].iter().position(|b| *b == b'\n');
        let at = at.map_or(out.len(), |i| half + i + 1);
        out.replace_range(..at, "(Earlier output was removed.)\n");
    }
}

/// The app's wgpu device, shared with the player (egui's, from `egui_wgpu::RenderState`).
#[derive(Debug, Clone)]
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

/// A movie being tested.
pub trait TestPlayer {
    /// Moves the movie's clock on by `dt` seconds (running frames and timers that are due).
    fn tick(&mut self, dt: f64);

    /// How long until the movie next needs a [`TestPlayer::tick`], in seconds.
    fn time_to_next_tick(&self) -> f64;

    /// Sets the size of the area the movie is shown in, in physical pixels, and the number of
    /// physical pixels per logical one. The movie is scaled to fit, as SWF Player's "show all".
    fn resize(&mut self, width: u32, height: u32, scale: f64);

    /// Draws the movie into [`TestPlayer::texture`] when it has changed; true if it drew.
    fn render(&mut self) -> bool;

    /// The texture drawn into (`Rgba8Unorm`, viewable as `Rgba8UnormSrgb`). It is replaced
    /// by [`TestPlayer::resize`].
    fn texture(&self) -> &wgpu::Texture;

    /// An input event of the area the movie is shown in. Positions are relative to the
    /// area's top left, in logical pixels.
    fn input(&mut self, event: &egui::Event);

    /// The pointer left the area.
    fn pointer_left(&mut self);

    /// The area gained or lost keyboard focus.
    fn focus(&mut self, focused: bool);

    /// `trace()` output since the last call, a line per trace.
    fn take_output(&mut self) -> String;

    /// The pointer over the movie, as the movie sets it.
    fn cursor(&self) -> egui::CursorIcon {
        egui::CursorIcon::Default
    }

    /// The movie's text field with the focus, for an input method.
    fn text_field(&mut self) -> Option<TextField> {
        None
    }

    /// How long a script has kept the movie from going on.
    fn held(&self) -> Option<std::time::Duration> {
        None
    }

    /// Ends the script that runs, and from now on any that runs long.
    fn stop_scripts(&mut self) {}

    /// Whether the player failed: the movie is over.
    fn ended(&self) -> bool {
        false
    }

    /// What the movie draws now, for View ▸ Show Redraw Regions ([`redraw::RedrawRegions`]).
    fn drawn(&mut self) -> Vec<redraw::Drawn> {
        Vec::new()
    }
}

/// A movie's right-click menu: see `RufflePlayer::context_menu`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MovieMenu {
    pub items: Vec<MovieMenuItem>,
    /// The player's sections allowed; `None` over a selectable text field (its own menu).
    pub builtins: Option<BuiltIns>,
}

/// One item of a [`MovieMenu`].
#[derive(Debug, Clone, PartialEq)]
pub struct MovieMenuItem {
    pub caption: String,
    pub enabled: bool,
    pub separator_before: bool,
    pub kind: MenuKind,
}

/// Whose item it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    /// The movie's own (`ContextMenu.customItems`).
    Custom,
    /// A text field's Cut, Copy, Paste, Delete, Select All.
    Text,
    /// The player's.
    BuiltIn,
}

/// The player's menu sections a movie allows (`ContextMenu.builtInItems`; a one-frame
/// movie has no play, loop, rewind, forward or back).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BuiltIns {
    pub zoom: bool,
    pub quality: bool,
    pub play: bool,
    pub loop_: bool,
    pub rewind: bool,
    pub forward_and_back: bool,
    pub print: bool,
}

/// What Test Movie's Bandwidth Profiler shows about a SWF (legacy 5.5's View ▸ Bandwidth Profiler).
#[derive(Debug, Clone, PartialEq)]
pub struct SwfStats {
    /// The file's length (compressed when it is).
    pub file_len: u64,
    /// The SWF uncompressed, header included.
    pub uncompressed_len: u64,
    /// The header's length (uncompressed).
    pub header_len: u64,
    /// Where each root frame's data ends (its ShowFrame's end), an offset after the header:
    /// what the player has to have to show the frame.
    pub frame_ends: Vec<u64>,
    /// The stage's size in pixels.
    pub width: f64,
    pub height: f64,
    pub frame_rate: f64,
}

impl SwfStats {
    /// The stats of `swf`; `None` when it isn't a SWF.
    pub fn of(swf: &[u8]) -> Option<Self> {
        let buf = ruffle_core::swf::decompress_swf(swf).ok()?;
        let data = &buf.data;
        let header = &buf.header;
        let uncompressed_len = u64::try_from(header.uncompressed_len()).ok()?;
        let header_len = uncompressed_len.saturating_sub(data.len() as u64);
        let mut frame_ends = Vec::new();
        let mut p = 0usize;
        while p + 2 <= data.len() {
            let h = u16::from_le_bytes([data[p], data[p + 1]]);
            let (code, mut len) = (h >> 6, usize::from(h & 63));
            let mut q = p + 2;
            if len == 63 {
                let b = data.get(q..q + 4)?;
                len = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
                q += 4;
            }
            p = q + len;
            match code {
                1 => frame_ends.push(p.min(data.len()) as u64),
                0 => break,
                _ => {}
            }
        }
        let size = header.stage_size();
        Some(Self {
            file_len: swf.len() as u64,
            uncompressed_len,
            header_len,
            frame_ends,
            width: size.width().to_pixels(),
            height: size.height().to_pixels(),
            frame_rate: header.frame_rate().to_f64(),
        })
    }

    /// Frame `i`'s (from 0) bytes.
    pub fn frame_size(&self, i: usize) -> u64 {
        let start = if i == 0 { 0 } else { self.frame_ends[i - 1] };
        self.frame_ends.get(i).map_or(0, |e| e - start)
    }

    /// Where frame `i`'s data ends in the file as it downloads: its uncompressed end scaled
    /// to the file's length (a compressed SWF's bytes arrive compressed).
    pub fn file_end(&self, i: usize) -> f64 {
        let end = (self.header_len + self.frame_ends.get(i).copied().unwrap_or(0)) as f64;
        end * self.file_len as f64 / self.uncompressed_len.max(1) as f64
    }

    /// How much of the SWF's data (an offset after the header, for the player) has arrived
    /// when `bytes` of the file have.
    pub fn data_arrived(&self, bytes: f64) -> u64 {
        let uncompressed = bytes * self.uncompressed_len as f64 / self.file_len.max(1) as f64;
        (uncompressed as u64).saturating_sub(self.header_len)
    }

    /// The frames to preload at `per_frame` bytes a frame so that playing never waits.
    pub fn preload_frames(&self, per_frame: f64) -> u64 {
        (0..self.frame_ends.len())
            .map(|i| (self.file_end(i) / per_frame.max(1.0)).floor() as i64 - i as i64)
            .max()
            .unwrap_or(0)
            .max(0) as u64
    }
}
