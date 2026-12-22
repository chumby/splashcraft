//! The document's bitmaps, decoded on first use for bitmap fills.

use std::collections::HashMap;
use std::sync::Arc;

use ide_model::Document;
use ide_xfl::bitmap::{self, BitmapData};

/// Bitmaps beyond this many pixels are not decoded.
const MAX_PIXELS: usize = 16 << 20;

/// A decoded bitmap: its pixels as stored, and ready to draw.
#[derive(Debug, Clone)]
pub struct Bitmap {
    pub width: i32,
    pub height: i32,
    /// Premultiplied `0xAARRGGBB` as decoded or set (`setBits` can store colour under zero alpha;
    /// legacy 5.5 keeps it).
    argb: Vec<u32>,
    pub pixmap: tiny_skia::Pixmap,
}

impl Bitmap {
    /// From premultiplied `0xAARRGGBB` pixels (`width * height`). `None` for an empty size.
    pub fn argb(width: i32, height: i32, pixels: &[u32]) -> Option<Self> {
        let c = crate::paint::Canvas::from_argb(pixels, width, height, false)?;
        Some(Self {
            width,
            height,
            argb: pixels.to_vec(),
            pixmap: c.pixmap,
        })
    }

    /// The pixels as premultiplied `0xAARRGGBB`, rows top to bottom.
    pub fn pixels(&self) -> Vec<u32> {
        self.argb.clone()
    }
}

/// A JPEG's pixels as RGB bytes and its size (`None` if it doesn't decode or is too big).
pub fn jpeg_rgb(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    use zune_jpeg::zune_core::{
        bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions,
    };
    let opts = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGB)
        .set_max_width(1 << 14)
        .set_max_height(1 << 14);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    let data = d.decode().ok()?;
    let info = d.info()?;
    let (w, h) = (usize::from(info.width), usize::from(info.height));
    if w * h > MAX_PIXELS || data.len() < w * h * 3 {
        return None;
    }
    Some((w, h, data))
}

/// A JPEG's pixels, opaque, as a bitmap (`None` if it doesn't decode or is too big).
fn decode_jpeg(bytes: &[u8]) -> Option<Bitmap> {
    let (w, h, data) = jpeg_rgb(bytes)?;
    let px: Vec<u32> = data
        .as_chunks::<3>()
        .0
        .iter()
        .take(w * h)
        .map(|v| 0xFF00_0000 | u32::from(v[0]) << 16 | u32::from(v[1]) << 8 | u32::from(v[2]))
        .collect();
    Bitmap::argb(w as i32, h as i32, &px)
}

/// Library bitmaps by name, numbered as the character ids that converted shapes refer to.
#[derive(Debug, Default)]
pub struct Bitmaps {
    ids: HashMap<String, u16>,
    /// Indexed by id − 1; `None` when the data is missing or does not decode.
    images: Vec<Option<Arc<Bitmap>>>,
    /// Embedded videos by item name: the id their frame is drawn as, the frame it holds and
    /// the stream's decoder.
    videos: HashMap<String, (u16, Option<usize>, Option<crate::video::Decoder>)>,
    /// What was decoded from which data, by item name: for the renderer after an edit too
    /// ([`Self::after_edit`]).
    decoded: HashMap<String, (Data, Arc<Bitmap>)>,
    /// The same of videos: the frame, its picture and the stream's decoder.
    video_frames: HashMap<String, VideoFrame>,
    pub warnings: Vec<String>,
}

/// An item's data file: while this holds it, no other data is at its address.
type Data = ide_model::Shared<Vec<u8>>;

#[derive(Debug)]
struct VideoFrame {
    data: Data,
    n: usize,
    image: Option<Arc<Bitmap>>,
    decoder: Option<crate::video::Decoder>,
}

/// The data file of media item `name`.
fn data_of<'a>(doc: &'a Document, name: &str) -> Option<&'a Data> {
    let item = (doc.dom.media.iter())
        .flat_map(|l| l.iter())
        .find(|m| m.name.as_deref() == Some(name))?;
    let href = (item.bitmap_data_href.as_deref()).or(item.video_data_href.as_deref())?;
    doc.other.files.get(&format!("bin/{href}"))
}

impl Bitmaps {
    /// An empty list that decodes nothing again `doc` has as it was when `self` decoded it.
    pub fn after_edit(self, doc: &Document) -> Self {
        let still = |name: &str, data: &Data| {
            data_of(doc, name).is_some_and(|d| ide_model::Shared::same(d, data))
        };
        let mut decoded = self.decoded;
        decoded.retain(|n, (d, _)| still(n, d));
        let mut video_frames = self.video_frames;
        for (name, (id, shown, decoder)) in self.videos {
            if let (Some(n), Some(data)) = (shown, data_of(doc, &name)) {
                // (Only kept when it is what was decoded: `video` put it there.)
                if let Some(v) = video_frames.get_mut(&name)
                    && ide_model::Shared::same(&v.data, data)
                {
                    v.n = n;
                    v.image = self.images.get(usize::from(id) - 1).cloned().flatten();
                    v.decoder = decoder;
                }
            }
        }
        video_frames.retain(|n, v| still(n, &v.data));
        Self {
            decoded,
            video_frames,
            ..Self::default()
        }
    }

    /// Adds a bitmap that isn't the library's (a compiled clip's live preview) and returns
    /// its id.
    pub fn add(&mut self, bitmap: Arc<Bitmap>) -> u16 {
        self.images.push(Some(bitmap));
        self.images.len() as u16
    }

    /// Puts `bitmap` in place of the one with id `id` (made by [`Self::add`]).
    pub fn set(&mut self, id: u16, bitmap: Arc<Bitmap>) {
        if let Some(slot) = self.images.get_mut(usize::from(id).wrapping_sub(1)) {
            *slot = Some(bitmap);
        }
    }

    /// The id of library bitmap `name`, decoding it the first time.
    pub fn id(&mut self, doc: &Document, name: &str) -> Option<u16> {
        if let Some(&id) = self.ids.get(name) {
            return Some(id);
        }
        let data = data_of(doc, name);
        let image = match (self.decoded.get(name), data) {
            (Some((of, b)), Some(d)) if ide_model::Shared::same(of, d) => Some(Arc::clone(b)),
            _ => {
                let b = self.load(doc, name).map(Arc::new);
                if let (Some(b), Some(d)) = (&b, data) {
                    (self.decoded).insert(name.to_owned(), (d.clone(), Arc::clone(b)));
                }
                b
            }
        };
        let id = u16::try_from(self.images.len() + 1).ok()?;
        self.images.push(image);
        self.ids.insert(name.to_owned(), id);
        Some(id)
    }

    /// The id of embedded video `name`'s frame `n` (the last past its end), decoded when it
    /// isn't the frame the id holds; `None` for a video object for ActionScript or a frame
    /// that doesn't decode.
    pub fn video(&mut self, doc: &Document, name: &str, n: usize) -> Option<u16> {
        let item = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(name))?;
        let bytes = doc
            .other
            .get(&format!("bin/{}", item.video_data_href.as_deref()?))?;
        let v = ide_xfl::video::decode(bytes)?;
        if v.codec == 0 || v.frames.is_empty() {
            return None;
        }
        if !self.videos.contains_key(name) {
            let id = u16::try_from(self.images.len() + 1).ok()?;
            let data = data_of(doc, name)?;
            let (was, image, dec) = match self.video_frames.get_mut(name) {
                Some(f) if ide_model::Shared::same(&f.data, data) => {
                    (Some(f.n), f.image.take(), f.decoder.take())
                }
                _ => (None, None, None),
            };
            let was = was.filter(|_| dec.is_some());
            self.images.push(image);
            let dec = dec.or_else(|| crate::video::Decoder::new(v.codec));
            let kept = VideoFrame {
                data: data.clone(),
                n: 0,
                image: None,
                decoder: None,
            };
            self.video_frames.insert(name.to_owned(), kept);
            if dec.is_none() {
                self.warnings
                    .push(format!("video {name:?}: codec {} isn't decoded", v.codec));
            }
            self.videos.insert(name.to_owned(), (id, was, dec));
        }
        let n = n.min(v.frames.len() - 1);
        let (id, shown, dec) = self.videos.get_mut(name)?;
        let id = *id;
        if *shown != Some(n) {
            *shown = Some(n);
            let pic = dec
                .as_mut()
                .and_then(|d| d.frame(&v.frames, n, (v.width, v.height)));
            self.images[usize::from(id) - 1] = pic
                .and_then(|(w, h, px)| Bitmap::argb(w as i32, h as i32, &px))
                .map(Arc::new);
        }
        self.get(id).map(|_| id)
    }

    pub fn get(&self, id: u16) -> Option<Arc<Bitmap>> {
        self.images.get(usize::from(id).checked_sub(1)?)?.clone()
    }

    /// The bitmap's size in pixels, if it decoded.
    pub fn size(&self, id: u16) -> Option<(i32, i32)> {
        self.get(id).map(|b| (b.width, b.height))
    }

    /// The library item's "Allow smoothing" setting.
    pub fn smoothing(doc: &Document, name: &str) -> bool {
        doc.dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(name))
            .and_then(|m| m.allow_smoothing)
            .unwrap_or(false)
    }

    /// Library bitmap `name`'s pixels: width, height and premultiplied `A R G B` words, rows
    /// top to bottom (`bitmapInstance.getBits`). JPEGs are decoded opaque.
    pub fn argb(doc: &Document, name: &str) -> Option<(u32, u32, Vec<u32>)> {
        let b = Self::default().load(doc, name)?;
        Some((b.width as u32, b.height as u32, b.pixels()))
    }

    fn load(&mut self, doc: &Document, name: &str) -> Option<Bitmap> {
        let item = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(name));
        let Some(href) = item.and_then(|m| m.bitmap_data_href.as_deref()) else {
            self.warnings
                .push(format!("bitmap {name:?}: not in the library"));
            return None;
        };
        let Some(bytes) = doc.other.get(&format!("bin/{href}")) else {
            self.warnings
                .push(format!("bitmap {name:?}: bin/{href} is missing"));
            return None;
        };
        match bitmap::decode(bytes) {
            Ok(BitmapData::Jpeg(j)) => {
                let b = decode_jpeg(&j);
                if b.is_none() {
                    self.warnings
                        .push(format!("bitmap {name:?}: JPEG does not decode"));
                }
                b
            }
            Ok(BitmapData::Argb {
                width,
                height,
                pixels,
                has_alpha,
            }) => {
                let _ = has_alpha;
                Bitmap::argb(width as i32, height as i32, &pixels)
            }
            Err(e) => {
                self.warnings.push(format!("bitmap {name:?}: {e}"));
                None
            }
        }
    }
}
