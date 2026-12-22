//! An ActionScript 3.0 FLVPlayback instance's video on the authoring stage, as legacy 5.5 shows it.
//!
//! - **Preview** (its right-click menu; on by default, not saved): the stage shows the video
//!   named by the `source` parameter, its first frame until played. With Preview off it shows
//!   the component's own live preview (a grey box with a play button).
//! - **Play / Pause / Rewind** run the video on the stage in real time. Playing stops at the
//!   end.
//! - **Add Cue Point** adds an ActionScript cue point named "New Cue Point" at the playhead,
//!   in whole seconds.
//! - **Export Frame** saves the frame shown as a PNG at the video's own size.
//!
//! The video is decoded with the decoders the stage uses for embedded video (Sorenson H.263,
//! VP6); others (H.264) show the live preview.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ide_command::ElementPath;
use ide_model::element::SymbolInstance;
use ide_render::bitmaps::Bitmap;
use web_time::Instant;

/// The class whose instances show their video.
pub const CLASS: &str = "fl.video.FLVPlayback";

/// A video file, its frames decoded as they are shown.
struct Flv {
    /// The pictures' size.
    size: (u32, u32),
    /// Each frame's time (ms).
    times: Vec<u32>,
    /// (kind: 5 a keyframe, 4 another; data), as `ide_render::video::Decoder` takes them.
    frames: Vec<(u32, Vec<u8>)>,
    decoder: ide_render::video::Decoder,
    /// The picture of the frame decoded last.
    last: Option<(usize, Arc<ide_render::video::Picture>)>,
}

impl Flv {
    fn read(bytes: &[u8]) -> Option<Flv> {
        let tags = ide_xfl::video::flv_tags(bytes)?;
        let mut codec = None;
        let mut times = Vec::new();
        let mut frames = Vec::new();
        for (ty, ts, body) in &tags {
            if *ty != 9 || body.len() < 2 {
                continue;
            }
            // Not pictures: VP6 / H.264 headers, info and command packets.
            let kind = body[0] >> 4;
            if kind == 5 {
                continue;
            }
            codec.get_or_insert(body[0] & 15);
            times.push(*ts);
            let data = ide_xfl::video::flv_data(body).to_vec();
            frames.push((if kind == 1 { 5 } else { 4 }, data));
        }
        let codec = codec?;
        let decoder = ide_render::video::Decoder::new(codec)?;
        let (_, data) = frames.iter().find(|(k, _)| *k == 5)?;
        let size = ide_render::video::frame_size(codec, data)?;
        Some(Flv {
            size,
            times,
            frames,
            decoder,
            last: None,
        })
    }

    /// The video's length (ms): its last frame's time.
    fn duration(&self) -> u32 {
        self.times.last().copied().unwrap_or(0)
    }

    /// The frame showing at `ms`.
    fn index_at(&self, ms: f64) -> usize {
        self.times
            .partition_point(|&t| f64::from(t) <= ms)
            .saturating_sub(1)
    }

    /// Frame `n`'s picture.
    fn picture(&mut self, n: usize) -> Option<Arc<ide_render::video::Picture>> {
        if let Some((i, p)) = &self.last
            && *i == n
        {
            return Some(p.clone());
        }
        let frames: Vec<(u32, &[u8])> = self
            .frames
            .iter()
            .map(|(k, d)| (*k, d.as_slice()))
            .collect();
        let p = Arc::new(self.decoder.frame(&frames, n, self.size)?);
        self.last = Some((n, p.clone()));
        Some(p)
    }
}

/// A playhead: where it stands (ms), and since when it plays from there.
#[derive(Debug, Clone, Copy, Default)]
struct Head {
    at: f64,
    since: Option<Instant>,
}

impl Head {
    fn now(&self) -> f64 {
        self.at
            + self
                .since
                .map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0)
    }
}

/// The stage's FLVPlayback videos: per instance (by its path) whether Preview is off and its
/// playhead; the files read.
#[derive(Default)]
pub struct FlvStage {
    off: HashSet<ElementPath>,
    heads: HashMap<ElementPath, Head>,
    /// By the file's path; `None`: it couldn't be read or decoded.
    files: HashMap<PathBuf, Option<Flv>>,
    /// What each shown instance (by `ide_render::preview_key`) has on the stage: its frame and
    /// box size.
    shown: HashMap<u64, (usize, (u32, u32))>,
}

impl std::fmt::Debug for FlvStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FlvStage")
            .field("off", &self.off)
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}

/// What the stage menu's video items do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoAct {
    Play,
    Pause,
    Rewind,
    AddCuePoint,
    Preview,
    SetSource,
    ExportFrame,
}

/// Whether `inst` shows its video: an ActionScript 3.0 FLVPlayback.
pub fn is_video_component(doc: &ide_model::Document, inst: &SymbolInstance) -> bool {
    if !inst.is_compiled_clip() {
        return false;
    }
    let Some(name) = inst.library_item_name.as_deref() else {
        return false;
    };
    doc.dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))
        .is_some_and(|m| {
            m.extra
                .attrs
                .iter()
                .any(|(k, v)| k == "actionscriptClass" && v == CLASS)
        })
}

/// The `source` parameter's file: as it is when absolute, else from the document's folder.
fn source_file(
    doc: &ide_model::Document,
    path: &ElementPath,
    fla: Option<&Path>,
) -> Option<PathBuf> {
    let ps = ide_command::component::params(doc, path)?;
    let v = &ps.iter().find(|p| p.kind == "Video Content Path")?.value;
    if v.is_empty() || v.contains("://") {
        return None;
    }
    let p = Path::new(v);
    Some(if p.is_absolute() {
        p.to_path_buf()
    } else {
        fla?.parent()?.join(p)
    })
}

/// The `scaleMode` parameter.
fn scale_mode(doc: &ide_model::Document, path: &ElementPath) -> String {
    ide_command::component::params(doc, path)
        .and_then(|ps| ps.into_iter().find(|p| p.name == "scaleMode"))
        .map_or_else(|| "maintainAspectRatio".to_owned(), |p| p.value)
}

/// The instance's box: its item's movie rectangle (pixels) and the instance's scale.
fn instance_box(
    doc: &ide_model::Document,
    inst: &SymbolInstance,
) -> Option<([f64; 4], (f64, f64))> {
    let name = inst.library_item_name.as_deref()?;
    let item = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))?;
    let px = |k: &str| {
        item.extra
            .attrs
            .iter()
            .find(|(a, _)| a == k)
            .and_then(|(_, v)| v.parse::<f64>().ok())
            .unwrap_or(0.0)
            / 20.0
    };
    let m = inst
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
    Some((
        [
            px("movieRectLeft"),
            px("movieRectTop"),
            px("movieRectRight"),
            px("movieRectBottom"),
        ],
        (m[0].hypot(m[1]), m[2].hypot(m[3])),
    ))
}

/// `pic` drawn into a `w` × `h` box as FLVPlayback's `scaleMode` places it: fitted keeping
/// its proportions (maintainAspectRatio), stretched (exactFit) or at its size (noScale),
/// centred; clear around it.
fn boxed(pic: &(u32, u32, Vec<u32>), w: u32, h: u32, mode: &str) -> Vec<u32> {
    let (pw, ph, px) = (pic.0.max(1), pic.1.max(1), &pic.2);
    let (bw, bh) = (f64::from(w), f64::from(h));
    let (sx, sy) = match mode {
        "exactFit" => (bw / f64::from(pw), bh / f64::from(ph)),
        "noScale" => (1.0, 1.0),
        _ => {
            let k = (bw / f64::from(pw)).min(bh / f64::from(ph));
            (k, k)
        }
    };
    let (dw, dh) = (f64::from(pw) * sx, f64::from(ph) * sy);
    let (ox, oy) = ((bw - dw) / 2.0, (bh - dh) / 2.0);
    let mut out = vec![0u32; (w * h) as usize];
    for y in 0..h {
        let fy = (f64::from(y) + 0.5 - oy) / sy;
        if fy < 0.0 || fy >= f64::from(ph) {
            continue;
        }
        let row = fy as u32 * pw;
        for x in 0..w {
            let fx = (f64::from(x) + 0.5 - ox) / sx;
            if fx < 0.0 || fx >= f64::from(pw) {
                continue;
            }
            out[(y * w + x) as usize] = px[(row + fx as u32) as usize];
        }
    }
    out
}

impl FlvStage {
    fn file(&mut self, p: &Path) -> Option<&mut Flv> {
        if !self.files.contains_key(p) {
            let f = std::fs::read(p).ok().and_then(|b| Flv::read(&b));
            self.files.insert(p.to_path_buf(), f);
        }
        self.files.get_mut(p)?.as_mut()
    }

    /// Whether Preview is on for the instance at `path`.
    pub fn preview_on(&self, path: &ElementPath) -> bool {
        !self.off.contains(path)
    }

    /// Whether the instance at `path` shows a video (Preview on and its source decodes): its
    /// Play, Pause, Rewind, Add Cue Point and Export Frame apply.
    pub fn showing(
        &mut self,
        doc: &ide_model::Document,
        path: &ElementPath,
        fla: Option<&Path>,
    ) -> bool {
        self.preview_on(path)
            && source_file(doc, path, fla).is_some_and(|f| self.file(&f).is_some())
    }

    /// Whether any video plays (the stage is drawn again).
    pub fn playing(&self) -> bool {
        self.heads.values().any(|h| h.since.is_some())
    }

    /// The playhead of the instance at `path` (ms).
    pub fn time(&self, path: &ElementPath) -> f64 {
        self.heads.get(path).map_or(0.0, Head::now)
    }

    pub fn play(&mut self, path: &ElementPath) {
        let h = self.heads.entry(path.clone()).or_default();
        if h.since.is_none() {
            h.since = Some(Instant::now());
        }
    }

    pub fn pause(&mut self, path: &ElementPath) {
        let h = self.heads.entry(path.clone()).or_default();
        *h = Head {
            at: h.now(),
            since: None,
        };
    }

    /// Back to the start; playing goes on from there.
    pub fn rewind(&mut self, path: &ElementPath) {
        let h = self.heads.entry(path.clone()).or_default();
        *h = Head {
            at: 0.0,
            since: h.since.map(|_| Instant::now()),
        };
    }

    /// Preview on or off; off stops it.
    pub fn toggle_preview(&mut self, path: &ElementPath) {
        if !self.off.remove(path) {
            self.off.insert(path.clone());
            self.pause(path);
        }
    }

    /// Add Cue Point's time: the playhead in whole seconds (probe: 4.x s gave 4000).
    pub fn cue_time(&self, path: &ElementPath) -> u32 {
        ((self.time(path) / 1000.0).floor() * 1000.0).max(0.0) as u32
    }

    /// Export Frame: the frame shown at the video's own size, as a PNG.
    pub fn frame_png(
        &mut self,
        doc: &ide_model::Document,
        path: &ElementPath,
        fla: Option<&Path>,
    ) -> Option<Vec<u8>> {
        let t = self.time(path);
        let f = self.file(&source_file(doc, path, fla)?)?;
        let n = f.index_at(t);
        let pic = f.picture(n)?;
        let (w, h, px) = (pic.0, pic.1, &pic.2);
        let rgb: Vec<u8> = px
            .iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect();
        let mut out = Vec::new();
        {
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().ok()?.write_image_data(&rgb).ok()?;
        }
        Some(out)
    }

    /// Puts each FLVPlayback instance of the frame shown into the renderer's video frames
    /// (`Previews::video`), and takes out those that no longer show one. Videos at their
    /// end stop.
    pub fn update(
        &mut self,
        doc: &ide_model::Document,
        timeline: Option<&ide_model::Timeline>,
        tl_ref: &ide_model::TimelineRef,
        frame: u32,
        fla: Option<&Path>,
        previews: &std::sync::Mutex<ide_render::Previews>,
    ) {
        let mut wanted: HashMap<u64, Arc<ide_render::Preview>> = HashMap::new();
        let mut keep: HashSet<u64> = HashSet::new();
        let mut here: Vec<(ElementPath, SymbolInstance)> = Vec::new();
        for (li, l) in timeline
            .and_then(|t| t.layers.as_ref())
            .into_iter()
            .flat_map(|x| x.iter())
            .enumerate()
        {
            let Some((ki, f)) =
                l.frames
                    .iter()
                    .flat_map(|x| x.iter())
                    .enumerate()
                    .find(|(_, f)| {
                        let i = f.index.unwrap_or(0);
                        i <= frame && frame < i + f.duration()
                    })
            else {
                continue;
            };
            for (ei, e) in f.elements.iter().flat_map(|x| x.iter()).enumerate() {
                if let ide_model::PageElement::SymbolInstance(i) = e
                    && is_video_component(doc, i)
                {
                    here.push((
                        ElementPath {
                            timeline: tl_ref.clone(),
                            layer: li,
                            keyframe: ki,
                            element: vec![ei],
                        },
                        i.clone(),
                    ));
                }
            }
        }
        for (path, inst) in here {
            if !self.preview_on(&path) {
                continue;
            }
            let Some(file) = source_file(doc, &path, fla) else {
                continue;
            };
            let Some(([l, t, r, b], (sx, sy))) = instance_box(doc, &inst) else {
                continue;
            };
            let (w, h) = (
                ((r - l) * sx).round().max(1.0) as u32,
                ((b - t) * sy).round().max(1.0) as u32,
            );
            let mode = scale_mode(doc, &path);
            let mut now = self.time(&path);
            let Some(f) = self.file(&file) else { continue };
            let end = f64::from(f.duration());
            if now >= end {
                now = end;
                if let Some(h) = self.heads.get_mut(&path)
                    && h.since.is_some()
                {
                    *h = Head {
                        at: end,
                        since: None,
                    };
                }
            }
            let Some(f) = self.file(&file) else { continue };
            let n = f.index_at(now);
            let key = ide_render::preview_key(&inst);
            keep.insert(key);
            if self.shown.get(&key) == Some(&(n, (w, h))) {
                continue;
            }
            let Some(f) = self.file(&file) else { continue };
            let Some(pic) = f.picture(n) else { continue };
            let px = boxed(&pic, w, h, &mode);
            let Some(bitmap) = Bitmap::argb(w as i32, h as i32, &px) else {
                continue;
            };
            self.shown.insert(key, (n, (w, h)));
            wanted.insert(
                key,
                Arc::new(ide_render::Preview {
                    bitmap: Arc::new(bitmap),
                    offset: (l * sx, t * sy),
                }),
            );
        }
        self.shown.retain(|k, _| keep.contains(k));
        let mut p = previews.lock().unwrap_or_else(|e| e.into_inner());
        let before = p.video.len();
        p.video.retain(|k, _| keep.contains(k));
        let changed = before != p.video.len() || !wanted.is_empty();
        p.video.extend(wanted);
        if changed {
            p.video_stamp += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// maintainAspectRatio fits and centres; exactFit stretches; noScale keeps the size.
    #[test]
    fn scale_modes() {
        let pic = (2, 1, vec![0xFFFF_0000, 0xFF00_FF00]);
        let b = boxed(&pic, 4, 4, "maintainAspectRatio");
        assert_eq!(
            &b[4..8],
            &[0xFFFF_0000, 0xFFFF_0000, 0xFF00_FF00, 0xFF00_FF00]
        );
        assert_eq!(b[0], 0);
        let b = boxed(&pic, 4, 2, "exactFit");
        assert!(b.iter().all(|&c| c != 0));
        let b = boxed(&pic, 4, 3, "noScale");
        assert_eq!(&b[4..8], &[0, 0xFFFF_0000, 0xFF00_FF00, 0]);
    }

    /// Add Cue Point's time is the playhead's whole seconds.
    #[test]
    fn cue_time_whole_seconds() {
        let mut s = FlvStage::default();
        let p = ElementPath {
            timeline: ide_model::TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            element: vec![0],
        };
        s.heads.insert(
            p.clone(),
            Head {
                at: 4_620.0,
                since: None,
            },
        );
        assert_eq!(s.cue_time(&p), 4000);
        s.rewind(&p);
        assert_eq!(s.cue_time(&p), 0);
    }
}
