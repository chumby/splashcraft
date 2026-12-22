//! Movies drawn offscreen to pixels: the authoring stage's live previews of compiled clips (AS2 v2
//! components), which legacy 5.5 draws by running the component with its parameters.
//! One GPU device is made on first use and kept for the thread.

use std::cell::RefCell;
use std::sync::Arc;

use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{FloatDuration, PlayerBuilder, ViewportDimensions};
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::descriptors::Descriptors;
use ruffle_render_wgpu::target::TextureTarget;
use ruffle_render_wgpu::wgpu;

/// A frame's pixels: RGBA, rows top to bottom, colour premultiplied by alpha.
#[derive(Clone, Debug)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The thread's device, never dropped: at thread exit wgpu-core's own thread-locals may
/// already be gone, and dropping a device then panics in a destructor (an abort). The
/// process ending frees it.
struct Kept(Option<Arc<Descriptors>>);

impl Drop for Kept {
    fn drop(&mut self) {
        std::mem::forget(self.0.take());
    }
}

thread_local! {
    static DEVICE: RefCell<Kept> = const { RefCell::new(Kept(None)) };
}

fn backend(width: u32, height: u32) -> Result<WgpuRenderBackend<TextureTarget>, String> {
    let shared = DEVICE.with(|d| d.borrow().0.clone());
    if let Some(desc) = shared {
        let target =
            TextureTarget::new(&desc.device, (width, height)).map_err(|e| e.to_string())?;
        return WgpuRenderBackend::new(desc, target).map_err(|e| e.to_string());
    }
    let b = WgpuRenderBackend::for_offscreen(
        (width, height),
        wgpu::Backends::PRIMARY,
        wgpu::PowerPreference::LowPower,
    )
    .map_err(|e| e.to_string())?;
    DEVICE.with(|d| d.borrow_mut().0 = Some(b.descriptors().clone()));
    Ok(b)
}

/// Plays `swf` for `frames` frames on a transparent `width` × `height` stage and returns the
/// last frame drawn.
pub fn render_movie(swf: &[u8], width: u32, height: u32, frames: u32) -> Result<Pixels, String> {
    let (width, height) = (width.max(1), height.max(1));
    let renderer = backend(width, height)?;
    let movie = SwfMovieData::from_data(swf, "file:///preview.swf".into(), None, None)
        .map_err(|e| e.to_string())?;
    let player = PlayerBuilder::new()
        .with_renderer(renderer)
        .with_movie(movie)
        .with_autoplay(true)
        .build();
    let mut p = player.lock().map_err(|e| e.to_string())?;
    p.set_window_mode("transparent");
    p.set_viewport_dimensions(ViewportDimensions {
        width,
        height,
        scale_factor: 1.0,
    });
    let rate = p.frame_rate().max(1.0);
    for _ in 0..frames.max(1) {
        p.tick(FloatDuration::from_secs(1.0 / rate));
    }
    p.render();
    let backend =
        <dyn std::any::Any>::downcast_mut::<WgpuRenderBackend<TextureTarget>>(p.renderer_mut())
            .ok_or("not an offscreen renderer")?;
    let image = backend.capture_frame().ok_or("no frame captured")?;
    let (w, h) = (image.width(), image.height());
    Ok(Pixels {
        width: w,
        height: h,
        rgba: image.into_raw(),
    })
}

/// Draws frames of `swf`'s main timeline, each given by number (from 1), at `scale` times the
/// stage size `width` × `height` (pixels): the timeline is sent to each frame and stopped
/// there, its frame scripts run, and the frame handed to `each` with the background colour
/// (or transparent). Stops at the first error from `each`.
pub fn render_frames(
    swf: &[u8],
    (width, height): (f64, f64),
    scale: f64,
    transparent: bool,
    frames: &[u16],
    each: &mut dyn FnMut(u16, Pixels) -> Result<(), String>,
) -> Result<(), String> {
    let w = ((width * scale).round() as u32).clamp(1, 8192);
    let h = ((height * scale).round() as u32).clamp(1, 8192);
    let renderer = backend(w, h)?;
    let movie = SwfMovieData::from_data(swf, "file:///extract.swf".into(), None, None)
        .map_err(|e| e.to_string())?;
    let player = PlayerBuilder::new()
        .with_renderer(renderer)
        .with_movie(movie)
        .with_autoplay(true)
        .build();
    let mut p = player.lock().map_err(|e| e.to_string())?;
    if transparent {
        p.set_window_mode("transparent");
    }
    p.set_viewport_dimensions(ViewportDimensions {
        width: w,
        height: h,
        scale_factor: 1.0,
    });
    // A first frame puts the root timeline in place.
    let rate = p.frame_rate().max(1.0);
    p.tick(FloatDuration::from_secs(1.0 / rate));
    for &n in frames {
        p.splashcraft_goto(n.max(1));
        p.render();
        let backend =
            <dyn std::any::Any>::downcast_mut::<WgpuRenderBackend<TextureTarget>>(p.renderer_mut())
                .ok_or("not an offscreen renderer")?;
        let image = backend.capture_frame().ok_or("no frame captured")?;
        let (iw, ih) = (image.width(), image.height());
        each(
            n,
            Pixels {
                width: iw,
                height: ih,
                rgba: image.into_raw(),
            },
        )?;
    }
    Ok(())
}
