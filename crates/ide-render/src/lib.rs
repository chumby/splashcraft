//! Draws the document model to ARGB pixels (PLAN §4 `ide-render`): elements become SWF
//! shape records ([`shape`], [`rec`]), as publish writes them, drawn with tiny-skia
//! ([`paint`]).
//!
//! M2 scope: shapes, groups, symbol instances (graphic symbols follow their loop settings;
//! movie clips and buttons show their first frame, as on the authoring stage), colour
//! effects, mask layers, bitmaps (instances and fills), classic text (with fonts the caller
//! supplies; see [`fonts`]), rectangle and oval primitives, classic tweens (with motion
//! guides) and shape tweens ([`morph`]), every filter and blend mode
//! ([`filters`]).

/// Marks a cached morph made from a keyframe's stored `<MorphShape>` (timeline coordinates).
const STORED_MORPH: u16 = 0xFFFF;

pub mod aa_text;
pub mod bitmaps;
pub mod filters;
pub mod fonts;
pub mod morph;
pub mod paint;
pub mod rec;
pub mod scale9;
pub mod shape;
pub mod styled;
pub mod text;
pub mod video;

use std::collections::HashMap;
use std::sync::Arc;

use std::rc::Rc;

use ide_model::geom::ColorTransform;
use ide_model::{Document, PageElement, SymbolItem, Timeline};
use paint::{Canvas, Painter, SUB};
pub use rec::Rgba;
use rec::{Cxform, DefineShape, Matrix as SwfMatrix, Twips, matrix_concat};
use tiny_skia as sk;

/// An ARGB8888 image (`0xAARRGGBB` per pixel, rows top to bottom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub argb: Vec<u32>,
}

impl Image {
    /// The pixels as RGB bytes.
    pub fn rgb(&self) -> Vec<u8> {
        self.argb
            .iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect()
    }
}

/// What part of the stage to draw, and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// Output size in pixels.
    pub width: u32,
    pub height: u32,
    /// Stage pixels per output pixel is `1 / zoom`.
    pub zoom: f64,
    /// The stage point (in stage pixels) at the output's top-left corner.
    pub origin: (f64, f64),
    /// Antialias factor: 1 draws without antialiasing (legacy 5.5's low quality); 2 or 4 antialias.
    pub aa_n: i32,
    /// Fill colour of the whole output; alpha 0 leaves it transparent.
    pub background: Rgba,
    /// The stage, `(width, height)` in stage pixels from (0, 0), filled with this colour on
    /// top of `background` (the authoring view: the stage on the pasteboard).
    pub stage: Option<(f64, f64, Rgba)>,
    /// Where the drawn timeline sits on the stage (`a b c d tx ty`, translation in stage
    /// pixels): the identity, or for a symbol edited in place its instance's matrix.
    pub matrix: [f64; 6],
    /// View ▸ Grid ▸ Show Grid: spacing (stage pixels) and colour, drawn on the stage under
    /// the artwork (or over the whole view without a stage).
    pub grid: Option<(f64, f64, Rgba)>,
    /// Snap to Pixels' pixel grid (at 400% and above): one line per stage pixel in this
    /// colour, on the stage under the artwork and the grid.
    pub pixel_grid: Option<Rgba>,
}

/// The identity matrix (`a b c d tx ty`).
pub const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// A rectangle `(x0, y0, x1, y1)`.
pub type Bounds = (f64, f64, f64, f64);

impl View {
    /// The whole stage at 100%, high quality, on the document's background colour.
    pub fn stage(doc: &Document) -> Self {
        let bg = shape::color(Some(doc.dom.background_color()), None);
        Self {
            width: doc.dom.width().round().max(1.0) as u32,
            height: doc.dom.height().round().max(1.0) as u32,
            zoom: 1.0,
            origin: (0.0, 0.0),
            aa_n: 4,
            background: bg,
            stage: None,
            matrix: IDENTITY,
            grid: None,
            pixel_grid: None,
        }
    }

    /// Stage twips to device units (1/[`SUB`] pixel).
    fn device_matrix(&self) -> SwfMatrix {
        let s = self.zoom * f64::from(SUB) / 20.0;
        let f = |v: f64| (v * 65536.0).round() as i32;
        let t = |v: f64, o: f64| Twips(((v - o) * 20.0 * s).round() as i32);
        let [a, b, c, d, tx, ty] = self.matrix;
        SwfMatrix {
            a: f(s * a),
            b: f(s * b),
            c: f(s * c),
            d: f(s * d),
            tx: t(tx, self.origin.0),
            ty: t(ty, self.origin.1),
        }
    }
}

/// Symbol timelines nest at most this deep (guards against recursive symbols).
const MAX_DEPTH: usize = 64;

pub use ide_model::TimelineRef;
pub use ide_tween::xfl::{classic_tween, color_terms};

/// One element of a timeline's frame: its layer (list order, top first), keyframe (in the
/// layer's frame list) and index in the keyframe's elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementRef {
    pub layer: usize,
    pub keyframe: usize,
    pub element: usize,
}

/// A group being edited: see [`Renderer::group_edit`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupEdit {
    pub timeline: TimelineRef,
    pub layer: usize,
    pub keyframe: usize,
    pub group: Vec<usize>,
}

/// Elements of one timeline drawn moved, without changing the document: the selection
/// while it is being dragged.
#[derive(Debug, Clone, PartialEq)]
pub struct Moving {
    pub timeline: TimelineRef,
    pub elements: Vec<ElementRef>,
    /// How far, in the timeline's pixels.
    pub by: (f64, f64),
}

/// Onion skinning on the authoring stage: the frames between the markers of one timeline.
/// Each layer shows of them what legacy 5.5 does:
///
/// - What stands still in a span is drawn once: in full where the playhead is in the span,
///   else faded as the first of its frames between the markers.
/// - A tween's frames are each drawn faded, the playhead's too. Only its first frame, the
///   keyframe itself, is drawn in full with the playhead on it.
/// - A locked layer shows the playhead's frame alone (a tween's faded as the last).
/// - With Edit Multiple Frames nothing is faded, and a tween shows its first frame alone,
///   when that is between the markers; a locked layer's shows as always.
#[derive(Debug, Clone, PartialEq)]
pub struct Onion {
    pub timeline: TimelineRef,
    /// The frames between the markers, the playhead's among them, in drawing order, each
    /// with its opacity (0–1).
    pub frames: Vec<(u32, f64)>,
    /// As outlines in each layer's outline colour (Onion Skin Outlines).
    pub outlines: bool,
    /// Edit Multiple Frames.
    pub multiple: bool,
}

/// How a layer shows in one pass of the stage's drawing with [`Onion`]: the frame drawn, the
/// playhead's, and whether this is the pass under the current frame's.
#[derive(Debug, Clone, Copy)]
struct OnionPass {
    first: u32,
    current: u32,
    under: bool,
    multiple: bool,
    /// The playhead is between the markers (anchored ones needn't hold it).
    within: bool,
}

/// The keyframe span of `layer` at `frame`: its index, the frame it starts on, and whether it
/// is a tween (the keyframe's picture shows on its first frame only).
pub fn span_shown(layer: &ide_model::Layer, frame: u32) -> Option<(usize, u32, bool)> {
    let frames = layer.frames.as_ref()?;
    let (k, f) = frames.iter().enumerate().find(|(_, f)| {
        let i = f.index.unwrap_or(0);
        i <= frame && frame < i + f.duration()
    })?;
    let tween = match f.tween_type.as_deref() {
        None | Some("none") => false,
        // With no keyframe to go to, the picture stands.
        Some("motion" | "shape") => frames.iter().nth(k + 1).is_some(),
        Some(_) => true,
    };
    Some((k, f.index.unwrap_or(0), tween && f.duration() > 1))
}

/// Whether Edit Multiple Frames shows unlocked `layer` at `frame`: a tween's keyframe alone,
/// all of what stands still.
fn edited_at(layer: &ide_model::Layer, frame: u32) -> bool {
    span_shown(layer, frame).is_some_and(|(_, start, tween)| !tween || frame == start)
}

impl OnionPass {
    /// Whether `layer` is drawn at `frame` in this pass.
    fn shows(&self, layer: &ide_model::Layer, frame: u32) -> bool {
        let Some((_, start, tween)) = span_shown(layer, frame) else {
            return !self.under;
        };
        let here = frame == self.current;
        let faded = tween && !self.multiple && here && frame != start && self.within;
        if layer.locked == Some(true) {
            return here && faded == self.under;
        }
        match (tween, self.multiple) {
            (true, true) => frame == start && here != self.under,
            (true, false) if here => faded == self.under,
            (true, false) => self.under,
            // The current frame's pass draws what the playhead is in.
            (false, _) if !self.under => true,
            (false, _) => {
                let on_it = span_shown(layer, self.current).is_some_and(|s| s.1 == start);
                !on_it && frame == start.max(self.first)
            }
        }
    }
}

/// Draws frames of one document. Keeps converted shapes between calls (by element address,
/// so the document must not change while a renderer holds it: build a new one after edits).
#[derive(Debug)]
pub struct Renderer {
    doc: Arc<Document>,
    /// Symbol library names to their file keys in `doc.symbols`.
    symbols: HashMap<String, String>,
    /// Converted shapes, by the address of the element they came from.
    shapes: HashMap<usize, DefineShape>,
    /// Shape tweens, by the address of their start keyframe's shape.
    morphs: HashMap<usize, rec::DefineMorphShape>,
    bitmaps: bitmaps::Bitmaps,
    fonts: Option<Arc<fonts::FontDb>>,
    /// Draw dynamic and input text's initial contents (the authoring stage does).
    pub dynamic_text: bool,
    /// Draw the edited timeline as the authoring stage shows it (hidden layers left out,
    /// guide layers shown, masks only while locked) instead of as it publishes.
    pub authoring: bool,
    /// Interpolate classic tweens between keyframes (off: show each keyframe's content).
    pub tweens: bool,
    /// Draw opaque solid fills black and the rest (translucent solids, gradients, bitmaps) white,
    /// each at its own coverage: on a black background, the pixels a published GIF dithers.
    pub fill_mask: bool,
    /// Problems seen while drawing (unknown symbols, raster out of memory), deduplicated.
    pub warnings: Vec<String>,
    /// Elements drawn moved (a drag in progress). Bounds and hit tests ignore it.
    pub moving: Option<Moving>,
    /// Onion skin frames drawn under the current frame.
    pub onion: Option<Onion>,
    /// Edit Multiple Frames: these frames of the timeline are selectable too (hit tests).
    pub edit_frames: Option<(TimelineRef, Vec<u32>)>,
    /// Editing inside a group: the timeline, layer and keyframe, and the group's indices from the
    /// keyframe's list (outermost first). Element references on that keyframe then count the
    /// group's members; only they can be selected.
    pub group_edit: Option<GroupEdit>,
    /// View ▸ Preview Mode ▸ Outlines: on the authoring stage every layer is drawn as
    /// outlines in its outline colour.
    pub outlines: bool,
    /// Antialias text (off for Preview Mode ▸ Anti-Alias, which smooths everything else).
    pub text_aa: bool,
    /// Shapes converted as outlines, by element address and colour.
    outline_shapes: HashMap<(usize, u32), DefineShape>,
    /// Readability and custom anti-aliased text drawn (`distance_text`), by
    /// [`aa_text::Key`]: kept, as working it out takes a while.
    aa_texts: HashMap<aa_text::Key, aa_text::Drawn>,
    /// Control ▸ Enable Simple Buttons: a button instance of the timeline drawn at another
    /// state's frame (1 Over, 2 Down) instead of Up.
    pub button_state: Option<(TimelineRef, ElementRef, u32)>,
    /// The frame `with_element` draws a button at (its hit test).
    hit_button_frame: Option<u32>,
    /// `with_element` draws the group being edited over the faded frame (taken by it).
    overlay_group: Option<()>,
    /// Draw (and measure) only this layer of the timeline drawn, unmasked: the Timeline's
    /// frame previews.
    pub solo_layer: Option<usize>,
    /// Compiled clips' live previews (shared with the session; see `Previews`).
    pub previews: Arc<std::sync::Mutex<Previews>>,
    /// The bitmap ids previews are drawn with, by key.
    preview_ids: HashMap<u64, u16>,
    /// The bitmap ids video frames (`Previews::video`) are drawn with, by key, and the frame
    /// each holds (its address).
    video_ids: HashMap<u64, (u16, usize)>,
}

/// Live previews of compiled clip instances (AS2 v2 components), which the authoring stage draws by
/// running each component with its parameters, as legacy 5.5 does. The renderer only draws them: it
/// lists the instances it has none for in `wanted`, and the app makes them
/// (`ide_publish::component_preview`, played offscreen) and puts them in `done`. Shared by the
/// renderers a session makes.
#[derive(Debug, Default)]
pub struct Previews {
    /// By `preview_key`: the image, or `None` when it couldn't be made.
    pub done: HashMap<u64, Option<Arc<Preview>>>,
    /// Instances to make previews of, by key.
    pub wanted: Vec<(u64, ide_model::element::SymbolInstance)>,
    /// FLVPlayback instances showing their video (Preview on): the frame shown, by key, drawn in
    /// place of the live preview.
    pub video: HashMap<u64, Arc<Preview>>,
    /// Counts changes to `video` (the stage is drawn again).
    pub video_stamp: u64,
}

/// One live preview: its pixels and where its corner is from the instance's origin
/// (pixels, in the instance's parent; scale, skew and rotation are in the image).
#[derive(Debug)]
pub struct Preview {
    pub bitmap: Arc<bitmaps::Bitmap>,
    pub offset: (f64, f64),
}

/// What a compiled clip instance's preview depends on: the instance without its position.
pub fn preview_key(i: &ide_model::element::SymbolInstance) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut i = i.clone();
    if let Some(m) = i.matrix.as_mut().and_then(|w| w.get_mut()) {
        m.tx = None;
        m.ty = None;
    }
    i.name = None;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ide_xfl::xml::XmlDoc::new(ide_model::XmlNode::to_xml(&i))
        .to_bytes()
        .hash(&mut h);
    h.finish()
}

/// A button symbol's frames: Up, Over, Down, Hit.
pub const BUTTON_OVER: u32 = 1;
pub const BUTTON_DOWN: u32 = 2;
pub const BUTTON_HIT: u32 = 3;

impl Renderer {
    pub fn new(doc: Arc<Document>) -> Self {
        let symbols = doc
            .symbols
            .iter()
            .filter_map(|(k, s)| Some((s.item.name.clone()?, k.clone())))
            .collect();
        Self {
            doc,
            symbols,
            shapes: HashMap::new(),
            morphs: HashMap::new(),
            bitmaps: bitmaps::Bitmaps::default(),
            fonts: None,
            dynamic_text: true,
            authoring: false,
            tweens: true,
            fill_mask: false,
            warnings: Vec::new(),
            moving: None,
            onion: None,
            edit_frames: None,
            group_edit: None,
            outlines: false,
            text_aa: true,
            outline_shapes: HashMap::new(),
            aa_texts: HashMap::new(),
            button_state: None,
            hit_button_frame: None,
            overlay_group: None,
            solo_layer: None,
            previews: Arc::default(),
            preview_ids: HashMap::new(),
            video_ids: HashMap::new(),
        }
    }

    /// The renderer of `doc`, what this one's document became by an edit: bitmaps and video
    /// frames whose data is the same aren't decoded again. Nothing else is kept: shapes are
    /// known by their addresses, which an edit changes.
    pub fn after_edit(mut self, doc: Arc<Document>) -> Self {
        let bitmaps = std::mem::take(&mut self.bitmaps).after_edit(&doc);
        Self {
            bitmaps,
            ..Self::new(doc)
        }
    }

    /// Lets go of the document (so that it can be changed in place), for
    /// [`Self::after_edit`].
    pub fn let_go(&mut self) {
        self.doc = Arc::new(Document::default());
        self.shapes.clear();
        self.morphs.clear();
        self.outline_shapes.clear();
    }

    /// Draws text with these fonts (without them, text is not drawn).
    pub fn with_fonts(mut self, fonts: Arc<fonts::FontDb>) -> Self {
        self.fonts = Some(fonts);
        self
    }

    pub fn document(&self) -> &Arc<Document> {
        &self.doc
    }

    /// The fonts text is drawn with.
    pub fn fonts(&self) -> Option<&Arc<fonts::FontDb>> {
        self.fonts.as_ref()
    }

    /// The symbol with this library name.
    pub fn symbol(&self, name: &str) -> Option<&SymbolItem> {
        self.doc
            .symbols
            .get(self.symbols.get(name)?)
            .map(|s| &s.item)
    }

    /// A library bitmap's pixels as `0xAARRGGBB` (premultiplied), with its size; `None` if
    /// it is missing or doesn't decode.
    pub fn bitmap_pixels(&mut self, name: &str) -> Option<(u32, u32, Vec<u32>)> {
        let doc = Arc::clone(&self.doc);
        let id = self.bitmaps.id(&doc, name)?;
        let b = self.bitmaps.get(id)?;
        Some((b.width.max(0) as u32, b.height.max(0) as u32, b.pixels()))
    }

    /// Embedded video `name`'s frame `n` as [`Renderer::bitmap_pixels`] gives a bitmap's
    /// (`None` for a video object for ActionScript or a frame that doesn't decode).
    pub fn video_pixels(&mut self, name: &str, n: usize) -> Option<(u32, u32, Vec<u32>)> {
        let doc = Arc::clone(&self.doc);
        let id = self.bitmaps.video(&doc, name, n)?;
        let b = self.bitmaps.get(id)?;
        Some((b.width.max(0) as u32, b.height.max(0) as u32, b.pixels()))
    }

    /// The timeline `t` names, if it exists.
    pub fn timeline(&self, t: &TimelineRef) -> Option<&Timeline> {
        match t {
            TimelineRef::Scene(i) => self.doc.scenes().nth(*i),
            TimelineRef::Symbol(name) => self.symbol(name)?.timeline(),
        }
    }

    /// Draws frame `frame` (0-based) of a scene or symbol timeline. A missing timeline draws
    /// only the background.
    pub fn render(&mut self, timeline: &TimelineRef, frame: u32, view: &View) -> Image {
        self.render_at(timeline, frame, 0, view)
    }

    /// Draws a timeline as the published movie shows it `ticks` frames after it started:
    /// the frame it has played to (see [`played`]), with movie clips playing too.
    pub fn render_ticks(&mut self, timeline: &TimelineRef, ticks: u32, view: &View) -> Image {
        let (frame, stall) = self
            .timeline(timeline)
            .map_or((0, 0), |tl| played(tl, ticks));
        self.render_at(timeline, frame, stall, view)
    }

    /// The bounds (twips: `x0 y0 x1 y1`) of frame `frame` of a timeline, with or without stroke
    /// widths: legacy 5.5 places default 9-slice guides from the first and clamps guides (on
    /// publish) to the second.
    pub fn timeline_bounds(
        &mut self,
        t: &TimelineRef,
        frame: u32,
        strokes: bool,
    ) -> Option<[f64; 4]> {
        let doc = Arc::clone(&self.doc);
        let tl = doc.timeline(t)?;
        self.content_box(&doc, tl, frame, &SwfMatrix::IDENTITY, 0, strokes)
    }

    /// The bounds (twips) of a timeline's frame through `m`, without stroke widths: what a 9-slice
    /// clip's outer parts are measured from (SWF Player maps a stroke's path, and the path at the
    /// content's edge lands where normal scaling puts it).
    fn content_box(
        &mut self,
        doc: &Document,
        tl: &Timeline,
        frame: u32,
        m: &SwfMatrix,
        depth: usize,
        strokes: bool,
    ) -> Option<[f64; 4]> {
        if depth > MAX_DEPTH {
            return None;
        }
        let _inside = ide_model::nest::Inside::enter("content box", tl)?;
        let mut r: Option<[f64; 4]> = None;
        let add = |r: &mut Option<[f64; 4]>, b: Option<[f64; 4]>| {
            if let Some(b) = b {
                *r = Some(match *r {
                    None => b,
                    Some(a) => [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ],
                });
            }
        };
        let solo = self.solo_layer.filter(|_| depth == 0);
        for (li, layer) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
            if matches!(layer.layer_type.as_deref(), Some("guide" | "folder"))
                || solo.is_some_and(|s| s != li)
            {
                continue;
            }
            let Some(f) = layer.frames.iter().flat_map(|l| l.iter()).find(|f| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration()
            }) else {
                continue;
            };
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                let b = self.element_box(doc, e, m, depth, strokes);
                add(&mut r, b);
            }
        }
        r
    }

    #[allow(clippy::too_many_arguments)]
    fn element_box(
        &mut self,
        doc: &Document,
        e: &PageElement,
        m: &SwfMatrix,
        depth: usize,
        strokes: bool,
    ) -> Option<[f64; 4]> {
        let rect_box = |r: &rec::Rect, m: &SwfMatrix| {
            let pts = [
                (r.x_min.0, r.y_min.0),
                (r.x_max.0, r.y_min.0),
                (r.x_min.0, r.y_max.0),
                (r.x_max.0, r.y_max.0),
            ]
            .map(|(x, y)| rec::transform_point(m, x, y));
            let f = |v: i32| f64::from(v);
            Some([
                pts.iter().map(|p| f(p.0)).fold(f64::MAX, f64::min),
                pts.iter().map(|p| f(p.1)).fold(f64::MAX, f64::min),
                pts.iter().map(|p| f(p.0)).fold(f64::MIN, f64::max),
                pts.iter().map(|p| f(p.1)).fold(f64::MIN, f64::max),
            ])
        };
        let pick = |d: &DefineShape| match d.edge_bounds {
            Some(r) if !strokes => r,
            _ => d.shape_bounds,
        };
        match e {
            PageElement::Shape(s) => {
                let key = s as *const _ as usize;
                if !self.shapes.contains_key(&key) {
                    let Renderer {
                        doc,
                        bitmaps,
                        shapes,
                        ..
                    } = self;
                    let def = shape::define_shape(s, &mut |name| {
                        Some((
                            bitmaps.id(doc, name)?,
                            bitmaps::Bitmaps::smoothing(doc, name),
                        ))
                    });
                    shapes.insert(key, def);
                }
                let def = self.shapes.get(&key)?;
                if def.records.is_empty() {
                    return None;
                }
                rect_box(&pick(def), &local(s.matrix.as_ref(), m))
            }
            PageElement::Primitive(p) => {
                let key = p as *const _ as usize;
                if !self.shapes.contains_key(&key) {
                    let Renderer {
                        doc,
                        bitmaps,
                        shapes,
                        ..
                    } = self;
                    let def = shape::primitive_shape(p, &mut |name| {
                        Some((
                            bitmaps.id(doc, name)?,
                            bitmaps::Bitmaps::smoothing(doc, name),
                        ))
                    });
                    shapes.insert(key, primitive_placed(&def, p));
                }
                let def = self.shapes.get(&key)?;
                rect_box(&pick(def), m)
            }
            PageElement::Group(g) => {
                let mut r: Option<[f64; 4]> = None;
                for x in g.members.iter().flat_map(|l| l.iter()) {
                    if let Some(b) = self.element_box(doc, x, m, depth, strokes) {
                        r = Some(match r {
                            None => b,
                            Some(a) => [
                                a[0].min(b[0]),
                                a[1].min(b[1]),
                                a[2].max(b[2]),
                                a[3].max(b[3]),
                            ],
                        });
                    }
                }
                r
            }
            PageElement::SymbolInstance(i) => {
                let name = i.library_item_name.as_deref()?;
                let sym = doc.symbols.get(self.symbols.get(name)?)?;
                let tl = sym.item.timeline()?;
                let frame = match i.symbol_type.as_deref() {
                    Some("graphic") => graphic_frame(i, 0, tl.frame_count()),
                    _ => 0,
                };
                self.content_box(
                    doc,
                    tl,
                    frame,
                    &local(i.matrix.as_ref(), m),
                    depth + 1,
                    strokes,
                )
            }
            PageElement::BitmapInstance(b) => {
                let name = b.library_item_name.as_deref()?;
                let id = self.bitmaps.id(doc, name)?;
                let (w, h) = self.bitmaps.size(id)?;
                let r = rec::Rect {
                    x_min: Twips(0),
                    y_min: Twips(0),
                    x_max: Twips(w * 20),
                    y_max: Twips(h * 20),
                };
                rect_box(&r, &local(b.matrix.as_ref(), m))
            }
            PageElement::Video(v) => {
                let (l, t, r, b) = v.frame();
                let tw = |x: f64| Twips((x * 20.0).round() as i32);
                let r = rec::Rect {
                    x_min: tw(l),
                    y_min: tw(t),
                    x_max: tw(r),
                    y_max: tw(b),
                };
                rect_box(&r, &local(v.matrix.as_ref(), m))
            }
            PageElement::Text(t) => {
                let l = (t.left.unwrap_or(0.0) * 20.0).round() as i32;
                let top = (t.top.unwrap_or(0.0) * 20.0).round() as i32;
                let r = rec::Rect {
                    x_min: Twips(l),
                    y_min: Twips(top),
                    x_max: Twips(l + (t.width.unwrap_or(0.0) * 20.0).round() as i32),
                    y_max: Twips(top + (t.height.unwrap_or(0.0) * 20.0).round() as i32),
                };
                rect_box(&r, &local(t.matrix.as_ref(), m))
            }
        }
    }

    /// The element list element references of a keyframe index: the keyframe's own, or,
    /// for the group being edited, its members.
    fn list_at<'a>(
        doc: &'a Document,
        group: Option<&GroupEdit>,
        timeline: &TimelineRef,
        layer: usize,
        keyframe: usize,
    ) -> Option<&'a ide_model::List<PageElement>> {
        let tl = doc.timeline(timeline)?;
        let l = tl.layers.as_ref()?.iter().nth(layer)?;
        let f = l.frames.as_ref()?.iter().nth(keyframe)?;
        let mut list = f.elements.as_ref()?;
        if let Some(g) = group
            && g.timeline == *timeline
            && g.layer == layer
            && g.keyframe == keyframe
        {
            for &i in &g.group {
                match list.items.get(i)? {
                    ide_model::Item::Typed(PageElement::Group(grp)) => {
                        list = grp.members.as_ref()?;
                    }
                    _ => return None,
                }
            }
        }
        Some(list)
    }

    /// The element `er` of `timeline` refers to (see [`Renderer::group_edit`]).
    fn element_at(&self, timeline: &TimelineRef, er: ElementRef) -> Option<&PageElement> {
        let list = Self::list_at(
            &self.doc,
            self.group_edit.as_ref(),
            timeline,
            er.layer,
            er.keyframe,
        )?;
        match list.items.get(er.element)? {
            ide_model::Item::Typed(e) => Some(e),
            ide_model::Item::Other(_) => None,
        }
    }

    /// [`Self::selectable`] with Edit Multiple Frames: of a tween the keyframe's own frame alone.
    pub fn edited(&self, timeline: &TimelineRef, frame: u32) -> Vec<ElementRef> {
        let mut all = self.selectable(timeline, frame);
        if let Some(tl) = self
            .doc
            .timeline(timeline)
            .filter(|_| self.group_edit.is_none())
        {
            let layers: Vec<_> = tl.layers.iter().flat_map(|l| l.iter()).collect();
            all.retain(|er| layers.get(er.layer).is_some_and(|l| edited_at(l, frame)));
        }
        all
    }

    /// The elements of a timeline's frame that can be selected on the authoring stage (visible,
    /// unlocked, not folder layers; guide layers are like any other), bottom to top. Inside a group
    /// being edited: its members.
    pub fn selectable(&self, timeline: &TimelineRef, frame: u32) -> Vec<ElementRef> {
        let Some(tl) = self.doc.timeline(timeline) else {
            return Vec::new();
        };
        if let Some(g) = self.group_edit.as_ref().filter(|g| g.timeline == *timeline) {
            let Some(list) = Self::list_at(&self.doc, Some(g), timeline, g.layer, g.keyframe)
            else {
                return Vec::new();
            };
            return list
                .items
                .iter()
                .enumerate()
                .filter(|(_, it)| matches!(it, ide_model::Item::Typed(e) if !e.is_locked()))
                .map(|(element, _)| ElementRef {
                    layer: g.layer,
                    keyframe: g.keyframe,
                    element,
                })
                .collect();
        }
        let mut out = Vec::new();
        let layers: Vec<_> = tl.layers.iter().flat_map(|l| l.iter()).collect();
        for (li, layer) in layers.iter().enumerate().rev() {
            if layer.visible == Some(false)
                || layer.locked == Some(true)
                || layer.layer_type.as_deref() == Some("folder")
            {
                continue;
            }
            let Some((ki, f)) =
                layer
                    .frames
                    .iter()
                    .flat_map(|l| l.iter())
                    .enumerate()
                    .find(|(_, f)| {
                        let i = f.index.unwrap_or(0);
                        i <= frame && frame < i + f.duration()
                    })
            else {
                continue;
            };
            // Element indices count the whole list (as JSFL and ide-command do); only typed
            // elements can be selected.
            // Locked elements (Arrange ▸ Lock) can't be selected.
            for (ei, it) in f.elements.iter().flat_map(|l| l.items.iter()).enumerate() {
                if matches!(it, ide_model::Item::Typed(e) if !e.is_locked()) {
                    out.push(ElementRef {
                        layer: li,
                        keyframe: ki,
                        element: ei,
                    });
                }
            }
        }
        out
    }

    /// Draws or collects one element of a frame, as the stage shows it at `frame` (tweened
    /// if it is in a classic tween). Returns the collected edges and the element's matrix
    /// (as drawn, so tweened), or `None` if the element doesn't exist.
    fn with_element(
        &mut self,
        (timeline, frame, er): (&TimelineRef, u32, ElementRef),
        view: &View,
        buf: &mut [u32],
        (w, h): (i32, i32),
        collect: bool,
    ) -> Option<(Vec<sk::Path>, [f64; 6])> {
        let doc = Arc::clone(&self.doc);
        let overlay = self.overlay_group.take().map(|()| {
            self.moving
                .as_ref()
                .filter(|m| m.timeline == *timeline && !m.elements.is_empty())
                .map(|m| {
                    let by = SwfMatrix {
                        tx: Twips((m.by.0 * 20.0).round() as i32),
                        ty: Twips((m.by.1 * 20.0).round() as i32),
                        ..SwfMatrix::IDENTITY
                    };
                    (m.elements.clone(), by)
                })
        });
        let tl = doc.timeline(timeline)?;
        let layer = tl.layers.as_ref()?.iter().nth(er.layer)?;
        let f = layer.frames.as_ref()?.iter().nth(er.keyframe)?;
        let list = Self::list_at(
            &doc,
            self.group_edit.as_ref(),
            timeline,
            er.layer,
            er.keyframe,
        )?;
        let ide_model::Item::Typed(e) = list.items.get(er.element)? else {
            return None;
        };
        let grouped = !std::ptr::eq(list, f.elements.as_ref()?);
        let offset = frame.saturating_sub(f.index.unwrap_or(0));
        let tweened = (!grouped && offset > 0 && f.tween_type.as_deref() == Some("motion"))
            .then(|| classic_tween(layer, None, f, offset))
            .flatten()
            .map(PageElement::SymbolInstance)
            .or_else(|| {
                (!grouped && ide_tween::xfl::is_posed(f, offset))
                    .then(|| ide_tween::xfl::motion_target(f, offset))
                    .flatten()
            })
            .or_else(|| {
                (!grouped && offset > 0)
                    .then(|| ide_tween::xfl::ik_pose(f, offset))
                    .flatten()
                    .and_then(|mut v| v.get_mut(er.element)?.take())
            });
        let e = tweened.as_ref().unwrap_or(e);
        let mut canvas = Canvas::from_argb(buf, w, h, view.aa_n > 1)?;
        let button_frame = self.hit_button_frame;
        let mut d = Draw {
            doc: &doc,
            root: view.device_matrix(),
            r: self,
            canvas: &mut canvas,
            width: w,
            height: h,
            clip: None,
            collect: collect.then(Vec::new),
            stall: 0,
            guided: None,
            scale: view.zoom,
            nested_spread: 0.0,
            bounds_pass: collect,
            moving: None,
            group: None,
            layer_index: None,
            path: Vec::new(),
            onion_pass: None,
            onion_locked: 256,
            outline: None,
            layer_rgb: 0,
            button_frame,
            button_state: None,
            in_layer: false,
            slice: None,
        };
        match overlay {
            // The group being edited, drawn over the faded frame: its members moved as the
            // drag in progress says.
            Some(moving) => {
                d.moving = moving;
                d.group_members(
                    e,
                    &[],
                    (er.layer, er.keyframe),
                    offset,
                    &view.device_matrix(),
                    &Cxform::IDENTITY,
                    1,
                );
            }
            None => d.element(e, offset, &view.device_matrix(), &Cxform::IDENTITY, 1),
        }
        let edges = d.collect.take();
        canvas.write_argb(buf);
        Some((edges.unwrap_or_default(), element_matrix(e)))
    }

    /// An element's own frame, as Free Transform's box follows it: its matrix (its local
    /// coordinates to the timeline's, tweened as drawn) and its bounds in those local
    /// coordinates `(x0, y0, x1, y1)`. An element without a matrix of its own (a raw
    /// shape) has the identity and its bounds on the timeline. A text field's box is its
    /// box with the 2-pixel gutter, as [`Renderer::element_rect`].
    pub fn element_frame(
        &mut self,
        timeline: &TimelineRef,
        frame: u32,
        er: ElementRef,
        view: &View,
    ) -> Option<([f64; 6], Bounds)> {
        let mut buf = [0u32; 1];
        let (edges, mut m) =
            self.with_element((timeline, frame, er), view, &mut buf, (1, 1), true)?;
        // Squashed flat (no inverse): the bounds on the timeline.
        if (m[0] * m[3] - m[1] * m[2]).abs() < 1e-9 {
            m = IDENTITY;
        }
        // A compiled clip: its box, not its preview's pixels (legacy 5.5's bounds).
        if let Some(rect) = self
            .instance_at(timeline, er)
            .filter(|i| i.is_compiled_clip())
            .and_then(|i| compiled_clip_rect(&self.doc, i))
        {
            return Some((m, rect));
        }
        // Output pixels → stage → timeline → the element's local coordinates.
        let back = invert(matrix_mul(view.matrix, m));
        let mut r: Option<(f64, f64, f64, f64)> = None;
        let mut add = |(x, y): (f64, f64)| {
            r = Some(match r {
                None => (x, y, x, y),
                Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x), d.max(y)),
            });
        };
        for e in &edges {
            for p in e.points() {
                let stage = (
                    view.origin.0 + f64::from(p.x) / view.zoom,
                    view.origin.1 + f64::from(p.y) / view.zoom,
                );
                add(apply(back, stage));
            }
        }
        if let Some(t) = self.text_at(timeline, er) {
            let (left, top) = (t.left.unwrap_or(0.0), t.top.unwrap_or(0.0));
            add((left - 2.0, top - 2.0));
            add((
                left + t.width.unwrap_or(0.0) + 2.0,
                top + t.height.unwrap_or(0.0) + 2.0,
            ));
        }
        r.map(|r| (m, r))
    }

    /// An element's bounds in `view`'s output pixels: `(x0, y0, x1, y1)`. A text field's bounds are
    /// its box with the 2-pixel gutter (as legacy 5.5's selection box and JSFL's bounds), however
    /// little of it the text fills.
    pub fn element_rect(
        &mut self,
        timeline: &TimelineRef,
        frame: u32,
        er: ElementRef,
        view: &View,
    ) -> Option<(f64, f64, f64, f64)> {
        let mut buf = [0u32; 1];
        let (edges, _) = self.with_element((timeline, frame, er), view, &mut buf, (1, 1), true)?;
        let mut r: Option<(f64, f64, f64, f64)> = None;
        // A compiled clip: its box, not its preview's pixels (legacy 5.5's bounds).
        if let Some(i) = self
            .instance_at(timeline, er)
            .filter(|i| i.is_compiled_clip())
            && let Some((x0, y0, x1, y1)) = compiled_clip_rect(&self.doc, i)
        {
            let m = i
                .matrix
                .as_ref()
                .and_then(|w| w.get())
                .map_or(IDENTITY, |m| m.values());
            for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                let (x, y) = apply(view.matrix, apply(m, (x, y)));
                let (x, y) = (
                    (x - view.origin.0) * view.zoom,
                    (y - view.origin.1) * view.zoom,
                );
                r = Some(match r {
                    None => (x, y, x, y),
                    Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x), d.max(y)),
                });
            }
            return r;
        }
        for e in &edges {
            for p in e.points() {
                let (x, y) = (f64::from(p.x), f64::from(p.y));
                r = Some(match r {
                    None => (x, y, x, y),
                    Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x), d.max(y)),
                });
            }
        }
        if let Some(t) = self.text_at(timeline, er) {
            let m = t
                .matrix
                .as_ref()
                .and_then(|w| w.get())
                .map_or(IDENTITY, |m| m.values());
            let (left, top) = (t.left.unwrap_or(0.0), t.top.unwrap_or(0.0));
            let (x0, y0) = (left - 2.0, top - 2.0);
            let (x1, y1) = (
                left + t.width.unwrap_or(0.0) + 2.0,
                top + t.height.unwrap_or(0.0) + 2.0,
            );
            let map = |m: [f64; 6], (x, y): (f64, f64)| {
                (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
            };
            for corner in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                let (x, y) = map(view.matrix, map(m, corner));
                let (x, y) = (
                    (x - view.origin.0) * view.zoom,
                    (y - view.origin.1) * view.zoom,
                );
                r = Some(match r {
                    None => (x, y, x, y),
                    Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x), d.max(y)),
                });
            }
        }
        r
    }

    /// The text field at `er` of `timeline`'s layers, if it is one.
    fn text_at(&self, timeline: &TimelineRef, er: ElementRef) -> Option<&ide_model::Text> {
        match self.element_at(timeline, er)? {
            PageElement::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Enable Simple Buttons: the button instance whose hit area is under output pixel `(x, y)` of
    /// `view`, if the topmost element there is one. A button's hit area is its Hit frame, or its Up
    /// frame when the Hit frame is empty (as in legacy 5.5).
    pub fn button_at(
        &mut self,
        timeline: &TimelineRef,
        frame: u32,
        view: &View,
        (x, y): (f64, f64),
    ) -> Option<ElementRef> {
        let small = View {
            width: 1,
            height: 1,
            origin: (view.origin.0 + x / view.zoom, view.origin.1 + y / view.zoom),
            aa_n: 1,
            stage: None,
            ..*view
        };
        for er in self.selectable(timeline, frame).into_iter().rev() {
            let hit_frame = self.button_hit_frame(timeline, er);
            self.hit_button_frame = hit_frame;
            let mut buf = [0u32; 1];
            let r = self.with_element((timeline, frame, er), &small, &mut buf, (1, 1), false);
            self.hit_button_frame = None;
            r?;
            if buf[0] >> 24 != 0 {
                return hit_frame.map(|_| er);
            }
        }
        None
    }

    /// For a button instance: the frame its hit area is drawn from (Hit, or Up without one).
    fn button_hit_frame(&self, timeline: &TimelineRef, er: ElementRef) -> Option<u32> {
        let Some(PageElement::SymbolInstance(i)) = self.element_at(timeline, er) else {
            return None;
        };
        if i.symbol_type.as_deref() != Some("button") {
            return None;
        }
        let name = i.library_item_name.as_deref()?;
        let sym = self
            .doc
            .symbols
            .get(self.symbols.get(name)?)?
            .item
            .timeline()?;
        let has_hit = sym.layers.iter().flat_map(|l| l.iter()).any(|l| {
            l.frames.iter().flat_map(|f| f.iter()).any(|f| {
                let i = f.index.unwrap_or(0);
                i <= BUTTON_HIT
                    && BUTTON_HIT < i + f.duration()
                    && f.elements
                        .as_ref()
                        .is_some_and(|e| e.iter().next().is_some())
            })
        });
        Some(if has_hit { BUTTON_HIT } else { 0 })
    }

    /// The topmost selectable element under output pixel `(x, y)` of `view`, if any. An
    /// element counts as under the point if it covers any pixel within 2 pixels of it.
    pub fn hit(
        &mut self,
        timeline: &TimelineRef,
        frame: u32,
        view: &View,
        (x, y): (f64, f64),
    ) -> Option<ElementRef> {
        let small = View {
            width: 5,
            height: 5,
            origin: (
                view.origin.0 + (x - 2.0) / view.zoom,
                view.origin.1 + (y - 2.0) / view.zoom,
            ),
            aa_n: 1,
            stage: None,
            ..*view
        };
        // Bottom to top: the other frames being edited (Edit Multiple Frames), then this one.
        let mut candidates: Vec<(u32, ElementRef)> = Vec::new();
        if let Some((t, frames)) = &self.edit_frames
            && t == timeline
        {
            for &f in frames.iter().filter(|&&f| f != frame) {
                for er in self.edited(timeline, f) {
                    if !candidates.iter().any(|(_, e)| *e == er) {
                        candidates.push((f, er));
                    }
                }
            }
        }
        let current = match &self.edit_frames {
            Some((t, _)) if t == timeline => self.edited(timeline, frame),
            _ => self.selectable(timeline, frame),
        };
        candidates.retain(|(_, e)| !current.contains(e));
        candidates.extend(current.into_iter().map(|er| (frame, er)));
        let stage_pt = (view.origin.0 + x / view.zoom, view.origin.1 + y / view.zoom);
        let slack = 2.0 / view.zoom;
        for (frame, er) in candidates.into_iter().rev() {
            // A text field counts anywhere inside its box (with the 2-pixel gutter).
            if self.text_box_hit(timeline, er, view, stage_pt, slack)
                || self.compiled_clip_hit(timeline, er, view, stage_pt)
            {
                return Some(er);
            }
            let mut buf = [0u32; 25];
            self.with_element((timeline, frame, er), &small, &mut buf, (5, 5), false)?;
            if buf.iter().any(|p| p >> 24 != 0) {
                return Some(er);
            }
        }
        None
    }

    /// Whether `er` is a compiled clip's instance whose box (its item's movie rectangle)
    /// holds stage point `p`: a component counts anywhere inside it.
    fn compiled_clip_hit(
        &self,
        timeline: &TimelineRef,
        er: ElementRef,
        view: &View,
        p: (f64, f64),
    ) -> bool {
        let Some(i) = self
            .instance_at(timeline, er)
            .filter(|i| i.is_compiled_clip())
        else {
            return false;
        };
        let Some((l, t, r, b)) = compiled_clip_rect(&self.doc, i) else {
            return false;
        };
        let m = i
            .matrix
            .as_ref()
            .and_then(|w| w.get())
            .map_or(IDENTITY, |m| m.values());
        let inv = |m: [f64; 6], (x, y): (f64, f64)| -> Option<(f64, f64)> {
            let det = m[0] * m[3] - m[1] * m[2];
            if det.abs() < 1e-12 {
                return None;
            }
            let (x, y) = (x - m[4], y - m[5]);
            Some(((m[3] * x - m[2] * y) / det, (m[0] * y - m[1] * x) / det))
        };
        inv(view.matrix, p)
            .and_then(|q| inv(m, q))
            .is_some_and(|(x, y)| x >= l && x <= r && y >= t && y <= b)
    }

    fn instance_at(
        &self,
        timeline: &TimelineRef,
        er: ElementRef,
    ) -> Option<&ide_model::element::SymbolInstance> {
        match self.element_at(timeline, er)? {
            PageElement::SymbolInstance(i) => Some(i),
            _ => None,
        }
    }

    /// Whether `er` is a text field whose box (with its 2-pixel gutter, plus `slack`) holds
    /// stage point `p` (stage pixels, before `view.matrix`).
    fn text_box_hit(
        &self,
        timeline: &TimelineRef,
        er: ElementRef,
        view: &View,
        p: (f64, f64),
        slack: f64,
    ) -> bool {
        let Some(t) = self.text_at(timeline, er) else {
            return false;
        };
        let m = t
            .matrix
            .as_ref()
            .and_then(|w| w.get())
            .map_or(IDENTITY, |m| m.values());
        let inv = |m: [f64; 6], (x, y): (f64, f64)| -> Option<(f64, f64)> {
            let det = m[0] * m[3] - m[1] * m[2];
            if det.abs() < 1e-12 {
                return None;
            }
            let (x, y) = (x - m[4], y - m[5]);
            Some(((m[3] * x - m[2] * y) / det, (m[0] * y - m[1] * x) / det))
        };
        let Some(local) = inv(view.matrix, p).and_then(|q| inv(m, q)) else {
            return false;
        };
        let (left, top) = (t.left.unwrap_or(0.0), t.top.unwrap_or(0.0));
        let (x0, y0) = (left - 2.0 - slack, top - 2.0 - slack);
        let (x1, y1) = (
            left + t.width.unwrap_or(0.0) + 2.0 + slack,
            top + t.height.unwrap_or(0.0) + 2.0 + slack,
        );
        (x0..=x1).contains(&local.0) && (y0..=y1).contains(&local.1)
    }

    /// Editing inside a group: draws the group over `under` (the frame drawn faded, of `view`'s
    /// size) as it is, its members where a drag in progress puts them (the rest of the stage is
    /// dimmed).
    pub fn render_group_onto(&mut self, frame: u32, view: &View, mut under: Image) -> Image {
        let Some(g) = self.group_edit.clone() else {
            return under;
        };
        let Some((&last, parent)) = g.group.split_last() else {
            return under;
        };
        self.group_edit = Some(GroupEdit {
            group: parent.to_vec(),
            ..g.clone()
        });
        self.overlay_group = Some(());
        let er = ElementRef {
            layer: g.layer,
            keyframe: g.keyframe,
            element: last,
        };
        let size = (under.width as i32, under.height as i32);
        let _ = self.with_element((&g.timeline, frame, er), view, &mut under.argb, size, false);
        self.overlay_group = None;
        self.group_edit = Some(g);
        under
    }

    /// One element alone on transparent pixels (premultiplied ARGB), as `view` shows the
    /// timeline it would be on: with its matrix, colour effect and filters, at its first
    /// frame. Export as Bitmap's picture of an instance.
    pub fn render_lone(&mut self, e: &PageElement, view: &View) -> Image {
        let (w, h) = (view.width.max(1) as i32, view.height.max(1) as i32);
        let mut argb = vec![0u32; (w * h) as usize];
        let doc = Arc::clone(&self.doc);
        if let Some(mut canvas) = Canvas::from_argb(&argb, w, h, view.aa_n > 1) {
            let mut d = Draw {
                doc: &doc,
                root: view.device_matrix(),
                r: self,
                canvas: &mut canvas,
                width: w,
                height: h,
                clip: None,
                collect: None,
                stall: 0,
                guided: None,
                scale: view.zoom,
                nested_spread: 0.0,
                bounds_pass: false,
                moving: None,
                group: None,
                layer_index: None,
                path: Vec::new(),
                onion_pass: None,
                onion_locked: 256,
                outline: None,
                layer_rgb: 0,
                button_frame: None,
                button_state: None,
                in_layer: false,
                slice: None,
            };
            d.element(e, 0, &view.device_matrix(), &Cxform::IDENTITY, 1);
            canvas.write_argb(&mut argb);
        }
        Image {
            width: w as u32,
            height: h as u32,
            argb,
        }
    }

    /// Draws a timeline's frame over `under` (an image of `view`'s size, such as another
    /// timeline drawn first), without filling the background or the stage.
    pub fn render_onto(
        &mut self,
        timeline: &TimelineRef,
        frame: u32,
        view: &View,
        under: Image,
    ) -> Image {
        self.draw_into(timeline, frame, 0, view, under.argb)
    }

    fn render_at(&mut self, timeline: &TimelineRef, frame: u32, stall: u32, view: &View) -> Image {
        let (w, h) = (view.width as i32, view.height as i32);
        let p = view.background;
        // A fully transparent background starts from transparent pixels: the result is
        // premultiplied ARGB with coverage in alpha (PNG publishing's "24-bit with Alpha").
        let bg = if p.a == 0 {
            0
        } else {
            u32::from(p.r) << 16 | u32::from(p.g) << 8 | u32::from(p.b) | 0xFF00_0000
        };
        let mut argb = vec![bg; (w * h) as usize];
        if let Some((sw, sh, c)) = view.stage {
            let px =
                |v: f64, o: f64, max: i32| (((v - o) * view.zoom).round() as i32).clamp(0, max);
            let (x0, x1) = (px(0.0, view.origin.0, w), px(sw, view.origin.0, w));
            let (y0, y1) = (px(0.0, view.origin.1, h), px(sh, view.origin.1, h));
            let fill = u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b) | 0xFF00_0000;
            for y in y0..y1 {
                argb[(y * w + x0) as usize..(y * w + x1) as usize].fill(fill);
            }
        }
        let grids = view
            .pixel_grid
            .map(|c| (1.0, 1.0, c))
            .into_iter()
            .chain(view.grid);
        for (gx, gy, c) in grids.filter(|&(gx, gy, _)| gx > 0.0 && gy > 0.0) {
            // Within the stage (else the whole view), one device pixel wide.
            let (x0, y0, x1, y1) = match view.stage {
                Some((sw, sh, _)) => (0.0, 0.0, sw, sh),
                None => (
                    view.origin.0,
                    view.origin.1,
                    view.origin.0 + f64::from(w) / view.zoom,
                    view.origin.1 + f64::from(h) / view.zoom,
                ),
            };
            let dev = |v: f64, o: f64| ((v - o) * view.zoom).round() as i32;
            let (dx0, dx1) = (dev(x0, view.origin.0).max(0), dev(x1, view.origin.0).min(w));
            let (dy0, dy1) = (dev(y0, view.origin.1).max(0), dev(y1, view.origin.1).min(h));
            let line = u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b) | 0xFF00_0000;
            let mut x = (x0 / gx).ceil() * gx;
            while x <= x1 {
                let d = dev(x, view.origin.0);
                if (0..w).contains(&d) {
                    for y in dy0..dy1 {
                        argb[(y * w + d) as usize] = line;
                    }
                }
                x += gx;
            }
            let mut y = (y0 / gy).ceil() * gy;
            while y <= y1 {
                let d = dev(y, view.origin.1);
                if (0..h).contains(&d) && dx0 < dx1 {
                    argb[(d * w + dx0) as usize..(d * w + dx1) as usize].fill(line);
                }
                y += gy;
            }
        }
        self.draw_into(timeline, frame, stall, view, argb)
    }

    fn draw_into(
        &mut self,
        timeline: &TimelineRef,
        frame: u32,
        stall: u32,
        view: &View,
        mut argb: Vec<u32>,
    ) -> Image {
        let (w, h) = (view.width as i32, view.height as i32);
        argb.resize((w * h) as usize, 0);
        let doc = Arc::clone(&self.doc);
        let tl = match timeline {
            TimelineRef::Scene(i) => doc.scenes().nth(*i),
            TimelineRef::Symbol(name) => self
                .symbols
                .get(name)
                .and_then(|k| doc.symbols.get(k))
                .and_then(|s| s.item.timeline()),
        };
        if let Some(tl) = tl
            && let Some(mut canvas) = Canvas::from_argb(&argb, w, h, view.aa_n > 1)
        {
            let moving = self
                .moving
                .as_ref()
                .filter(|m| m.timeline == *timeline && !m.elements.is_empty())
                .map(|m| {
                    let by = SwfMatrix {
                        tx: Twips((m.by.0 * 20.0).round() as i32),
                        ty: Twips((m.by.1 * 20.0).round() as i32),
                        ..SwfMatrix::IDENTITY
                    };
                    (m.elements.clone(), by)
                });
            let button_state = self
                .button_state
                .as_ref()
                .filter(|(t, _, _)| t == timeline)
                .map(|(_, er, f)| (*er, *f));
            let group = self
                .group_edit
                .as_ref()
                .filter(|g| g.timeline == *timeline)
                .map(|g| (g.layer, g.keyframe, g.group.clone()));
            let mut d = Draw {
                doc: &doc,
                root: view.device_matrix(),
                r: self,
                canvas: &mut canvas,
                width: w,
                height: h,
                clip: None,
                collect: None,
                stall,
                guided: None,
                scale: view.zoom,
                nested_spread: 0.0,
                bounds_pass: false,
                moving,
                group,
                layer_index: None,
                path: Vec::new(),
                onion_pass: None,
                onion_locked: 256,
                outline: None,
                layer_rgb: 0,
                button_frame: None,
                button_state,
                in_layer: false,
                slice: None,
            };
            // Onion skin frames first, under the current one.
            let onion =
                d.r.onion
                    .as_ref()
                    .filter(|o| o.timeline == *timeline)
                    .cloned();
            if let Some(o) = onion {
                let first = o.frames.first().map_or(frame, |f| f.0);
                let strongest = o.frames.iter().map(|f| f.1).fold(0.0, f64::max);
                let pass = OnionPass {
                    first,
                    current: frame,
                    under: true,
                    multiple: o.multiple,
                    within: o.frames.iter().any(|f| f.0 == frame),
                };
                for &(f, alpha) in &o.frames {
                    d.onion_pass = Some(pass);
                    let a = (alpha.clamp(0.0, 1.0) * 256.0).round() as i32;
                    d.onion_locked = (strongest.clamp(0.0, 1.0) * 256.0).round() as i32;
                    let cx = Cxform {
                        mult: [256, 256, 256, a],
                        add: [0; 4],
                    };
                    d.outline = o.outlines.then_some(0);
                    d.timeline(tl, f, &view.device_matrix(), &cx, 0);
                }
                d.outline = None;
                d.onion_pass = Some(OnionPass {
                    under: false,
                    ..pass
                });
            }
            d.timeline(tl, frame, &view.device_matrix(), &Cxform::IDENTITY, 0);
            canvas.write_argb(&mut argb);
        }
        for w in std::mem::take(&mut self.bitmaps.warnings) {
            self.warn(w);
        }
        Image {
            width: view.width,
            height: view.height,
            argb,
        }
    }

    fn warn(&mut self, msg: String) {
        if !self.warnings.contains(&msg) {
            self.warnings.push(msg);
        }
    }
}

struct Draw<'a, 'd> {
    doc: &'d Document,
    /// The stage's (the drawn timeline's) matrix to device: 3D clips are seen in its space.
    root: SwfMatrix,
    r: &'a mut Renderer,
    canvas: &'a mut Canvas,
    /// Output size in pixels.
    width: i32,
    height: i32,
    /// The mask the objects being drawn are clipped by.
    clip: Option<Rc<sk::Mask>>,
    /// While drawing a mask layer, or finding bounds: the outlines drawn (device pixels),
    /// collected instead of drawn.
    collect: Option<Vec<sk::Path>>,
    /// Ticks the timeline being drawn has spent stopped on its current frame: movie clips on
    /// it keep playing meanwhile.
    stall: u32,
    /// The motion guide of the layer being drawn, if it has one.
    guided: Option<&'d ide_model::Layer>,
    /// Device pixels per stage pixel (filter sizes are in stage pixels).
    scale: f64,
    /// While finding a filtered instance's bounds: the largest spread of filters nested in
    /// it (device pixels), which the collected edges don't show.
    nested_spread: f64,
    /// Collecting edges for bounds (strokes included) rather than for a mask.
    bounds_pass: bool,
    /// The elements of the drawn timeline (depth 0) to draw moved, and the move.
    moving: Option<(Vec<ElementRef>, SwfMatrix)>,
    /// The drawn timeline's group being edited (layer, keyframe, indices): `moving` then
    /// names its members.
    group: Option<(usize, usize, Vec<usize>)>,
    /// The index of the depth-0 layer about to be drawn (`None` inside nested timelines).
    layer_index: Option<usize>,
    /// Drawing with onion skin or Edit Multiple Frames: what each layer shows.
    onion_pass: Option<OnionPass>,
    /// The opacity (of 256) a locked layer's tweened frame gets in it.
    onion_locked: i32,
    /// Drawing outlines in this colour (0xRRGGBB) instead of fills and strokes.
    outline: Option<u32>,
    /// The outline colour of the depth-0 layer being drawn (video instances show in it).
    layer_rgb: u32,
    /// The frame the next button instance drawn shows (taken by it; Up otherwise).
    button_frame: Option<u32>,
    /// The drawn timeline's (depth 0) button instance shown at another state, and the frame.
    button_state: Option<(ElementRef, u32)>,
    /// Drawing into the buffer of an instance with the Layer blend mode: Erase and Alpha act on it.
    /// Elsewhere SWF Player draws an Erase instance as nothing.
    in_layer: bool,
    /// The timelines being drawn, outermost first: one already here isn't drawn again (legacy 5.5
    /// refuses to make a symbol contain itself; a damaged file still can).
    path: Vec<*const Timeline>,
    /// Inside a 9-slice instance: matrices passed down are in its symbol's space (twips),
    /// and leaves are drawn through the slicing.
    slice: Option<scale9::Slice>,
}

impl<'d> Draw<'_, 'd> {
    fn timeline(
        &mut self,
        tl: &'d Timeline,
        frame: u32,
        mat: &SwfMatrix,
        cx: &Cxform,
        depth: usize,
    ) {
        let key: *const Timeline = tl;
        if depth > MAX_DEPTH || self.path.contains(&key) {
            return;
        }
        self.path.push(key);
        self.timeline_layers(tl, frame, mat, cx, depth);
        self.path.pop();
    }

    fn timeline_layers(
        &mut self,
        tl: &'d Timeline,
        frame: u32,
        mat: &SwfMatrix,
        cx: &Cxform,
        depth: usize,
    ) {
        let layers: Vec<_> = tl.layers.iter().flat_map(|l| l.iter()).collect();
        let kind = |i: usize| layers.get(i).and_then(|l| l.layer_type.as_deref());
        let masked_by = |i: usize| {
            layers[i]
                .parent_layer_index
                .map(|p| p as usize)
                .filter(|&p| kind(p) == Some("mask"))
        };
        // Layers are listed top first; draw bottom first. A mask's layers sit directly under
        // it, so they are drawn when the mask is reached, clipped by it.
        // On the authoring stage (the timeline being edited), hidden layers don't draw, guide
        // layers do, and a mask only masks while it is locked (masked layers too); nested
        // timelines draw as they publish.
        let authoring = self.r.authoring && depth == 0;
        let locked = |i: usize| layers[i].locked == Some(true);
        let onion = self.onion_pass.filter(|_| depth == 0);
        let unseen = |i: usize| authoring && layers[i].visible == Some(false);
        let hidden = |i: usize| unseen(i) || onion.is_some_and(|o| !o.shows(layers[i], frame));
        let fade = self.onion_locked;
        let faded = |i: usize| {
            let mut c = *cx;
            if locked(i) && onion.is_some_and(|o| o.under) {
                c.mult[3] = fade;
            }
            c
        };
        let mask_on = |i: usize| !authoring || locked(i);
        let solo = self.r.solo_layer.filter(|_| depth == 0);
        for i in (0..layers.len()).rev() {
            // A mask that masks is drawn with its layers, which have their own frames.
            let masks =
                kind(i) == Some("mask") && solo.is_none() && self.collect.is_none() && mask_on(i);
            if (if masks {
                unseen(i) || !(0..layers.len()).any(|j| masked_by(j) == Some(i) && !hidden(j))
            } else {
                hidden(i)
            }) || solo.is_some_and(|s| s != i)
            {
                continue;
            }
            // One layer alone (the Timeline's previews): its own content, masks ignored, as legacy
            // 5.5 shows a mask's and a masked layer's.
            if solo.is_some() {
                if kind(i) != Some("folder") {
                    self.layer_index = Some(i);
                    self.layer(layers[i], frame, mat, cx, depth);
                }
                continue;
            }
            match kind(i) {
                Some("folder") => {}
                Some("guide") if !authoring => {}
                Some("mask") if self.collect.is_none() && mask_on(i) => {
                    self.layer_index = (depth == 0).then_some(i);
                    let edges = self.collect_mask(layers[i], frame, mat, depth);
                    let saved = self.clip.clone();
                    // An empty mask shows nothing of its layers.
                    let mask = self.canvas.mask(&edges, saved.as_deref()).map(Rc::new);
                    for j in (0..layers.len()).rev().filter(|&j| masked_by(j) == Some(i)) {
                        if hidden(j) {
                            continue;
                        }
                        // An unlocked masked layer on the authoring stage is drawn unclipped.
                        self.clip = if !authoring || locked(j) {
                            mask.clone()
                        } else {
                            saved.clone()
                        };
                        self.layer_index = (depth == 0).then_some(j);
                        self.layer(layers[j], frame, mat, &faded(j), depth);
                    }
                    self.clip = saved;
                }
                _ if self.collect.is_none() && masked_by(i).is_some_and(mask_on) => {}
                _ => {
                    let guide = layers[i]
                        .parent_layer_index
                        .and_then(|p| layers.get(p as usize).copied())
                        .filter(|g| g.layer_type.as_deref() == Some("guide"));
                    self.guided = guide;
                    self.layer_index = (depth == 0).then_some(i);
                    self.layer(layers[i], frame, mat, &faded(i), depth);
                    self.guided = None;
                }
            }
        }
    }

    /// The fill edges of a mask layer's frame (strokes never mask).
    fn collect_mask(
        &mut self,
        layer: &'d ide_model::Layer,
        frame: u32,
        mat: &SwfMatrix,
        depth: usize,
    ) -> Vec<sk::Path> {
        let saved = self.collect.replace(Vec::new());
        self.layer(layer, frame, mat, &Cxform::IDENTITY, depth);
        std::mem::replace(&mut self.collect, saved).unwrap_or_default()
    }

    fn layer(
        &mut self,
        layer: &'d ide_model::Layer,
        frame: u32,
        mat: &SwfMatrix,
        cx: &Cxform,
        depth: usize,
    ) {
        let li = self.layer_index.take();
        // Outlines in the (top-level) layer's colour: Onion Skin Outlines, or the layer's
        // outline view on the authoring stage.
        let saved_outline = self.outline;
        if li.is_some() {
            self.layer_rgb = layer_color(layer);
        }
        if li.is_some()
            && (self.outline.is_some()
                || (self.r.authoring && (layer.outline == Some(true) || self.r.outlines)))
        {
            self.outline = Some(layer_color(layer));
        }
        self.layer_body(layer, frame, mat, cx, depth, li);
        self.outline = saved_outline;
    }

    fn layer_body(
        &mut self,
        layer: &'d ide_model::Layer,
        frame: u32,
        mat: &SwfMatrix,
        cx: &Cxform,
        depth: usize,
        li: Option<usize>,
    ) {
        let Some((ki, f)) =
            layer
                .frames
                .iter()
                .flat_map(|l| l.iter())
                .enumerate()
                .find(|(_, f)| {
                    let i = f.index.unwrap_or(0);
                    i <= frame && frame < i + f.duration()
                })
        else {
            return;
        };
        let offset = frame - f.index.unwrap_or(0);
        if offset > 0
            && self.r.tweens
            && f.tween_type.as_deref() == Some("shape")
            && self.shape_tween(layer, f, offset, &self.leaf(mat), cx)
        {
            return;
        }
        if ide_tween::xfl::is_posed(f, offset)
            && self.r.tweens
            && let Some(tweened) = ide_tween::xfl::motion_target(f, offset)
        {
            self.element(&tweened, offset, mat, cx, depth);
            return;
        }
        if offset > 0
            && self.r.tweens
            && f.tween_type.as_deref() == Some("motion")
            && let Some(tweened) = classic_tween(layer, self.guided.take(), f, offset)
        {
            self.element(
                &PageElement::SymbolInstance(tweened),
                offset,
                mat,
                cx,
                depth,
            );
            return;
        }
        // An armature's pose at this frame (its saved per-frame matrices).
        let posed = (offset > 0 && self.r.tweens)
            .then(|| ide_tween::xfl::ik_pose(f, offset))
            .flatten();
        let items = f.elements.iter().flat_map(|l| l.items.iter()).enumerate();
        for (ei, it) in items {
            let ide_model::Item::Typed(e) = it else {
                continue;
            };
            let e = posed
                .as_ref()
                .and_then(|p| p.get(ei)?.as_ref())
                .unwrap_or(e);
            let er = li.map(|layer| ElementRef {
                layer,
                keyframe: ki,
                element: ei,
            });
            // The group being edited: its members are the ones that can be moved.
            if let Some(er) = er
                && let Some((gl, gk, path)) = &self.group
                && (er.layer, er.keyframe) == (*gl, *gk)
            {
                if path.first() == Some(&ei) {
                    let rest = path[1..].to_vec();
                    self.group_members(e, &rest, (er.layer, er.keyframe), offset, mat, cx, depth);
                } else {
                    self.element(e, offset, mat, cx, depth);
                }
                continue;
            }
            let moved = er.and_then(|er| {
                let (els, by) = self.moving.as_ref()?;
                els.contains(&er).then(|| matrix_concat(by, mat))
            });
            self.button_frame = match (self.button_state, er) {
                (Some((b, f)), Some(er)) if b == er => Some(f),
                _ => None,
            };
            self.element(e, offset, moved.as_ref().unwrap_or(mat), cx, depth);
        }
    }

    /// Draws the group being edited (`rest`: the indices still to go down), its members
    /// moved as `moving` says.
    #[allow(clippy::too_many_arguments)]
    fn group_members(
        &mut self,
        e: &PageElement,
        rest: &[usize],
        (layer, keyframe): (usize, usize),
        offset: u32,
        mat: &SwfMatrix,
        cx: &Cxform,
        depth: usize,
    ) {
        let PageElement::Group(g) = e else {
            self.element(e, offset, mat, cx, depth);
            return;
        };
        let items = g.members.iter().flat_map(|l| l.items.iter()).enumerate();
        for (i, it) in items {
            let ide_model::Item::Typed(m) = it else {
                continue;
            };
            match rest.split_first() {
                Some((&next, more)) if next == i => {
                    self.group_members(m, more, (layer, keyframe), offset, mat, cx, depth);
                }
                Some(_) => self.element(m, offset, mat, cx, depth),
                None => {
                    let er = ElementRef {
                        layer,
                        keyframe,
                        element: i,
                    };
                    let moved = self
                        .moving
                        .as_ref()
                        .and_then(|(els, by)| els.contains(&er).then(|| matrix_concat(by, mat)));
                    self.element(m, offset, moved.as_ref().unwrap_or(mat), cx, depth);
                }
            }
        }
    }

    fn element(
        &mut self,
        e: &PageElement,
        offset: u32,
        mat: &SwfMatrix,
        cx: &Cxform,
        depth: usize,
    ) {
        match e {
            PageElement::Shape(s) => {
                let m = local(s.matrix.as_ref(), mat);
                self.shape(s, &m, cx);
            }
            PageElement::Group(g) => {
                // Members are stored in the group's parent space; the group's own matrix
                // only records its transform for the Transform panel.
                for e in g.members.iter().flat_map(|l| l.iter()) {
                    self.element(e, offset, mat, cx, depth);
                }
            }
            PageElement::SymbolInstance(i) => {
                // Display ▸ Visible off: not on the stage either.
                if i.is_visible == Some(false) && i.symbol_type.as_deref() != Some("graphic") {
                    return;
                }
                let name = i.library_item_name.as_deref().unwrap_or("");
                let doc = self.doc;
                let Some(sym) = self
                    .r
                    .symbols
                    .get(name)
                    .and_then(|k| doc.symbols.get(k))
                    .map(|s| &s.item)
                else {
                    // A compiled clip (an AS2 v2 component): its live preview.
                    if i.is_compiled_clip() {
                        self.compiled_clip(i, mat, cx);
                    } else {
                        self.r.warn(format!("missing symbol {name:?}"));
                    }
                    return;
                };
                // An AS3 UI component on the authoring stage: its live preview once made, its
                // symbol's frame until then.
                if i.is_component() && self.r.authoring && self.compiled_clip(i, mat, cx) {
                    return;
                }
                let Some(tl) = sym.timeline() else { return };
                let mut m = local(i.matrix.as_ref(), mat);
                let mut c = *cx;
                if let Some(t) = i.color.as_ref().and_then(|w| w.get()) {
                    c.concat(&cxform(t));
                }
                let (frame, stall) = match i.symbol_type.as_deref().unwrap_or("movie clip") {
                    "graphic" => (graphic_frame(i, offset, tl.frame_count()), self.stall),
                    // Movie clips play when published; the authoring stage shows frame 1.
                    "movie clip" if !self.r.authoring => played(tl, offset + self.stall),
                    // Up, unless Enable Simple Buttons shows another state.
                    "button" => (self.button_frame.take().unwrap_or(0), self.stall),
                    _ => (0, self.stall),
                };
                let filters: Vec<&ide_model::style::Filter> = i
                    .filters
                    .iter()
                    .flat_map(|l| l.iter())
                    .filter(|f| f.is_enabled != Some(false))
                    .collect();
                let saved = std::mem::replace(&mut self.stall, stall);
                if !filters.is_empty() && self.collect.is_some() {
                    self.nested_spread = self.nested_spread.max(spread(&filters, self.scale));
                }
                let blend = i.blend_mode.as_deref().unwrap_or("normal");
                let own_buffer = !filters.is_empty() || !matches!(blend, "normal" | "pass");
                let kind = i.symbol_type.as_deref().unwrap_or("movie clip");
                // Inside a 9-slice clip only graphic symbols are sliced; anything else is
                // drawn normally from here down.
                let saved_slice = self.slice;
                if self.slice.is_some() && (kind != "graphic" || own_buffer) {
                    m = self.leaf(&m);
                    self.slice = None;
                }
                // A 9-slice movie clip (outside other slicing): its content is drawn in its
                // symbol's space through the slicing.
                if self.slice.is_none()
                    && kind == "movie clip"
                    && !own_buffer
                    && let Some(slice) = self.slicing(i, sym, tl, frame, mat, m, depth)
                {
                    self.slice = Some(slice);
                    m = SwfMatrix::IDENTITY;
                }
                // A 3D clip: drawn flat, then seen through the perspective.
                if let Some(m3) = i
                    .matrix_3d
                    .as_deref()
                    .and_then(ide_model::three_d::Matrix3D::parse)
                    .filter(|_| !i.is_compiled_clip())
                {
                    let fx = Effects {
                        filters: &filters,
                        blend,
                    };
                    self.three_d(tl, frame, &m, mat, &c, depth, &m3, &fx);
                } else if !own_buffer || self.collect.is_some() {
                    self.timeline(tl, frame, &m, &c, depth + 1);
                } else {
                    let fx = Effects {
                        filters: &filters,
                        blend,
                    };
                    self.filtered(Content::Timeline(tl, frame), &m, &c, depth, &fx);
                }
                self.slice = saved_slice;
                self.stall = saved;
            }
            // The authoring stage shows a video object as its box and diagonals in the layer's
            // colour, embedded video as its frame (`offset` frames into its keyframe); published, a
            // video object without a stream shows nothing.
            PageElement::Video(v) => {
                let name = v.library_item_name.as_deref().unwrap_or("");
                let doc = self.doc;
                if let Some(id) = self.r.bitmaps.video(doc, name, offset as usize) {
                    let m = self.leaf(&local(v.matrix.as_ref(), mat));
                    let key = (v as *const _ as usize) | 2;
                    if !self.r.shapes.contains_key(&key) {
                        let Some(size) = self.r.bitmaps.size(id) else {
                            return;
                        };
                        self.r
                            .shapes
                            .insert(key, shape::bitmap_shape(id, size, false));
                    }
                    self.draw_plain(key, &m, cx);
                    return;
                }
                if !self.r.authoring {
                    return;
                }
                let key = v as *const _ as usize;
                let (l, t, r, b) = v.frame();
                let tw = |x: f64| (x * 20.0).round() as i32;
                self.r
                    .shapes
                    .entry(key)
                    .or_insert_with(|| shape::video_shape((tw(l), tw(t), tw(r), tw(b))));
                let m = self.leaf(&local(v.matrix.as_ref(), mat));
                let saved = self.outline;
                self.outline = Some(saved.unwrap_or(self.layer_rgb));
                self.draw(key, &m, cx);
                self.outline = saved;
            }
            PageElement::BitmapInstance(b) => {
                let m = self.leaf(&local(b.matrix.as_ref(), mat));
                let name = b.library_item_name.as_deref().unwrap_or("");
                let doc = self.doc;
                // Desktop SWF Player and the authoring stage draw a bitmap shown exactly 1:1
                // crisply, smoothing or not. So 1:1 bitmaps take the unsmoothed shape.
                let one_to_one = m.b == 0
                    && m.c == 0
                    && [m.a, m.d]
                        .iter()
                        .all(|&v| (i64::from(v) * 20 - (i64::from(SUB) << 16)).abs() < 64);
                let key = (b as *const _ as usize) | usize::from(one_to_one);
                if !self.r.shapes.contains_key(&key) {
                    let Some(id) = self.r.bitmaps.id(doc, name) else {
                        return;
                    };
                    let Some(size) = self.r.bitmaps.size(id) else {
                        return;
                    };
                    let smooth = !one_to_one && bitmaps::Bitmaps::smoothing(doc, name);
                    self.r
                        .shapes
                        .insert(key, shape::bitmap_shape(id, size, smooth));
                }
                self.draw_plain(key, &m, cx);
            }
            PageElement::Text(t) => {
                let Some(fonts) = self.r.fonts.clone() else {
                    return;
                };
                if t.kind != "DOMStaticText" && !self.r.dynamic_text {
                    return;
                }
                let filters: Vec<&ide_model::style::Filter> = (t.filters.iter())
                    .flat_map(|l| l.iter())
                    .filter(|f| f.is_enabled != Some(false))
                    .collect();
                if filters.is_empty() {
                    self.text(t, &fonts, mat, cx);
                } else if self.collect.is_some() {
                    self.nested_spread = self.nested_spread.max(spread(&filters, self.scale));
                    self.text(t, &fonts, mat, cx);
                } else {
                    // Not through a 9-slice clip's slicing, like a filtered clip.
                    let m = match self.slice {
                        Some(_) => self.leaf(mat),
                        None => *mat,
                    };
                    let slice = self.slice.take();
                    let fx = Effects {
                        filters: &filters,
                        blend: "normal",
                    };
                    self.filtered(Content::Text(t, fonts), &m, cx, depth, &fx);
                    self.slice = slice;
                }
            }
            PageElement::Primitive(p) => {
                let key = p as *const _ as usize;
                if !self.r.shapes.contains_key(&key) {
                    let Renderer {
                        doc,
                        bitmaps,
                        shapes,
                        ..
                    } = &mut *self.r;
                    let def = shape::primitive_shape(p, &mut |name| {
                        Some((
                            bitmaps.id(doc, name)?,
                            bitmaps::Bitmaps::smoothing(doc, name),
                        ))
                    });
                    shapes.insert(key, primitive_placed(&def, p));
                }
                self.draw(key, mat, cx);
            }
        }
    }

    /// Draws a text field, its filters aside.
    fn text(&mut self, t: &ide_model::Text, fonts: &fonts::FontDb, mat: &SwfMatrix, cx: &Cxform) {
        let key = t as *const _ as usize;
        // The border shape is cached under the element's address + 1.
        if !self.r.shapes.contains_key(&(key | 1))
            && let Some(b) = text::border_shape(t)
        {
            self.r.shapes.insert(key | 1, b);
        }
        if self.r.shapes.contains_key(&(key | 1)) {
            let m = self.leaf(&local(t.matrix.as_ref(), mat));
            self.draw_plain(key | 1, &m, cx);
        }
        if !self.r.shapes.contains_key(&key) {
            let lay = text::layout(t, fonts, text::Platform::Windows);
            for m in &lay.missing {
                self.r.warn(format!("font {m:?} missing"));
            }
            self.r.shapes.insert(key, text::text_shape(&lay));
        }
        let k = (1 << 16) / text::SUBTWIPS;
        let scale = SwfMatrix {
            a: k,
            d: k,
            ..SwfMatrix::IDENTITY
        };
        let m = matrix_concat(&scale, &self.leaf(&local(t.matrix.as_ref(), mat)));
        // Bitmap text (no anti-alias): drawn aliased in stage pixels, and at other zooms those
        // pixels magnified, as legacy 5.5 shows it while authoring.
        if t.font_rendering_mode.as_deref() == Some("bitmap") && self.bitmap_text(key, &m, cx) {
            return;
        }
        // Readability and custom anti-aliasing, as legacy 5.5's stage shows them.
        if self.r.authoring
            && self.canvas.aa
            && self.r.text_aa
            && let Some((th, sh)) = aa_text::params(
                t.font_rendering_mode.as_deref(),
                t.anti_alias_thickness.unwrap_or(0.0),
                t.anti_alias_sharpness.unwrap_or(0.0),
            )
            && self.distance_text(key, &m, cx, th, sh)
        {
            return;
        }
        let aa = self.canvas.aa;
        self.canvas.aa = aa && self.r.text_aa;
        self.draw_plain(key, &m, cx);
        self.canvas.aa = aa;
    }

    /// Draws what an instance drawn into its own buffer holds.
    fn content(&mut self, what: &Content<'_, 'd>, mat: &SwfMatrix, cx: &Cxform, depth: usize) {
        match what {
            Content::Timeline(tl, frame) => self.timeline(tl, *frame, mat, cx, depth),
            Content::Text(t, fonts) => self.text(t, fonts, mat, cx),
        }
    }

    /// Puts pixel `src` (premultiplied) on device pixel `i` with a blend mode, as far as the
    /// mask lets it show.
    fn put(&mut self, i: usize, blend: &str, src: filters::Px) {
        let cover = match self.clip.as_ref().map(|m| m.data().get(i)) {
            Some(Some(0)) => return,
            Some(Some(&v)) => f32::from(v) / 255.0,
            _ => 1.0,
        };
        let dst = filters::from_argb(self.canvas.get(i));
        let mut px = filters::blend(blend, src, dst);
        if cover < 1.0 {
            for k in 0..4 {
                px[k] = dst[k] + (px[k] - dst[k]) * cover;
            }
        }
        self.canvas.set(i, filters::to_argb(px));
    }

    fn shape(&mut self, s: &ide_model::Shape, mat: &SwfMatrix, cx: &Cxform) {
        let key = s as *const _ as usize;
        if !self.r.shapes.contains_key(&key) {
            let Renderer {
                doc,
                bitmaps,
                shapes,
                ..
            } = &mut *self.r;
            let def = shape::define_shape(s, &mut |name| {
                Some((
                    bitmaps.id(doc, name)?,
                    bitmaps::Bitmaps::smoothing(doc, name),
                ))
            });
            shapes.insert(key, def);
        }
        self.draw(key, mat, cx);
    }

    /// Draws `what` (a symbol's timeline, a text field) into its own buffer, applies `filters`, and composites the
    /// result over what is drawn so far. The buffer covers the instance's bounds (found by
    /// collecting its edges first) plus how far the filters spread.
    fn filtered(
        &mut self,
        what: Content<'_, 'd>,
        mat: &SwfMatrix,
        cx: &Cxform,
        depth: usize,
        fx: &Effects<'_>,
    ) {
        let (filters, blend) = (fx.filters, fx.blend);
        if blend == "erase" && !self.in_layer {
            return;
        }
        let (cx, group_alpha) = apart(cx, blend);
        let cx = &cx;
        // Bounds, in device pixels.
        let saved = self.collect.replace(Vec::new());
        let saved_spread = std::mem::replace(&mut self.nested_spread, 0.0);
        let saved_pass = std::mem::replace(&mut self.bounds_pass, true);
        self.content(&what, mat, cx, depth + 1);
        self.bounds_pass = saved_pass;
        let edges = std::mem::replace(&mut self.collect, saved).unwrap_or_default();
        let nested = std::mem::replace(&mut self.nested_spread, saved_spread);
        if edges.is_empty() {
            return;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for e in &edges {
            let b = e.bounds();
            x0 = x0.min(b.left());
            y0 = y0.min(b.top());
            x1 = x1.max(b.right());
            y1 = y1.max(b.bottom());
        }
        // Filters spread (plus a little for antialiasing).
        let pad = (4.0 + nested + spread(filters, self.scale)).ceil() as i32;
        let bx0 = (x0.floor() as i32 - pad).max(0);
        let by0 = (y0.floor() as i32 - pad).max(0);
        let bx1 = (x1.floor() as i32 + 1 + pad).min(self.width);
        let by1 = (y1.floor() as i32 + 1 + pad).min(self.height);
        if bx0 >= bx1 || by0 >= by1 {
            return;
        }
        let (w, h) = (bx1 - bx0, by1 - by0);
        let shifted = SwfMatrix {
            tx: Twips(mat.tx.0 - bx0 * SUB),
            ty: Twips(mat.ty.0 - by0 * SUB),
            ..*mat
        };
        let mut off = vec![0u32; (w * h) as usize];
        if let Some(mut canvas) = Canvas::from_argb(&off, w, h, self.canvas.aa) {
            let mut d = Draw {
                doc: self.doc,
                root: SwfMatrix {
                    tx: Twips(self.root.tx.0 - bx0 * SUB),
                    ty: Twips(self.root.ty.0 - by0 * SUB),
                    ..self.root
                },
                r: &mut *self.r,
                canvas: &mut canvas,
                width: w,
                height: h,
                clip: None,
                collect: None,
                stall: self.stall,
                guided: None,
                scale: self.scale,
                nested_spread: 0.0,
                bounds_pass: false,
                moving: None,
                group: None,
                layer_index: None,
                path: self.path.clone(),
                onion_pass: None,
                onion_locked: 256,
                outline: self.outline,
                layer_rgb: self.layer_rgb,
                button_frame: None,
                button_state: None,
                in_layer: self.in_layer || blend == "layer",
                slice: None,
            };
            d.content(&what, &shifted, cx, depth + 1);
            canvas.write_argb(&mut off);
        }
        let mut px: Vec<filters::Px> = off.iter().map(|&v| filters::from_argb(v)).collect();
        filters::apply(filters, &mut px, w as usize, h as usize, self.scale);
        fade(&mut px, group_alpha);
        let stride = self.width;
        for y in 0..h {
            let row = ((by0 + y) * stride + bx0) as usize;
            for x in 0..w {
                let src = px[(y * w + x) as usize];
                if src[3] > 0.0 {
                    self.put(row + x as usize, blend, src);
                }
            }
        }
    }

    /// Draws a 3D clip's timeline (`m`: its 2D matrix to device, `parent`: its parent's) seen
    /// through the document's perspective after its `matrix3D`: flat into a buffer, where its
    /// filters are done, then mapped through the plane's homography and blended. Finding bounds or
    /// hits, its outline is the seen quadrilateral of its flat bounds.
    #[allow(clippy::too_many_arguments)]
    fn three_d(
        &mut self,
        tl: &'d Timeline,
        frame: u32,
        m: &SwfMatrix,
        parent: &SwfMatrix,
        cx: &Cxform,
        depth: usize,
        m3: &ide_model::three_d::Matrix3D,
        fx: &Effects<'_>,
    ) {
        if fx.blend == "erase" && !self.in_layer && self.collect.is_none() {
            return;
        }
        let (cx, group_alpha) = apart(cx, fx.blend);
        let cx = &cx;
        use ide_model::three_d::{invert3, map_h};
        // Parent pixels → device pixels, and the plane's homography in device pixels.
        let [a, b, c, d, tx, ty] = parent.values();
        let k = 20.0 / f64::from(SUB);
        let p = [
            [a * k, c * k, tx / f64::from(SUB)],
            [b * k, d * k, ty / f64::from(SUB)],
            [0.0, 0.0, 1.0],
        ];
        let Some(pi) = invert3(&p) else { return };
        // Seen in the stage's space (as the player does: the root's projection): the parent's
        // matrix to the stage joins the clip's 3D matrix.
        let [ra, rb, rc, rd, rtx, rty] = self.root.values();
        let rt = [
            [ra * k, rc * k, rtx / f64::from(SUB)],
            [rb * k, rd * k, rty / f64::from(SUB)],
            [0.0, 0.0, 1.0],
        ];
        let Some(rti) = invert3(&rt) else { return };
        let to_stage = {
            let mut o = [[0.0; 3]; 3];
            for (i, row) in o.iter_mut().enumerate() {
                for (j, v) in row.iter_mut().enumerate() {
                    *v = (0..3).map(|q| rti[i][q] * p[q][j]).sum();
                }
            }
            o
        };
        let [[aa, ac, atx], [ab, ad, aty], _] = to_stage;
        let r = &m3.r;
        let joined = ide_model::three_d::Matrix3D {
            r: [0, 1, 2].map(|i| {
                [
                    r[i][0] * aa + r[i][1] * ac,
                    r[i][0] * ab + r[i][1] * ad,
                    r[i][2],
                ]
            }),
            t: [
                m3.t[0] * aa + m3.t[1] * ac + atx,
                m3.t[0] * ab + m3.t[1] * ad + aty,
                m3.t[2],
            ],
        };
        let h = self.doc.dom.perspective().homography(&joined);
        let mul = |x: &[[f64; 3]; 3], y: &[[f64; 3]; 3]| {
            let mut o = [[0.0; 3]; 3];
            for (i, row) in o.iter_mut().enumerate() {
                for (j, v) in row.iter_mut().enumerate() {
                    *v = (0..3).map(|q| x[i][q] * y[q][j]).sum();
                }
            }
            o
        };
        let dh = mul(&mul(&rt, &h), &pi);
        // Its filters are worked out in the clip's own space, so they grow with its scale and turn
        // with it (look.fla frame 7; a flat clip's don't): it is drawn along its own axes then,
        // `own` pixels to one of its own, and the rest of its matrix is done with the perspective.
        let [a, b, c, d, tx, ty] = m.values();
        let placed = [
            [a * k, c * k, tx / f64::from(SUB)],
            [b * k, d * k, ty / f64::from(SUB)],
            [0.0, 0.0, 1.0],
        ];
        let own = ((a * d - b * c).abs().sqrt() * k).min(16.0 * self.scale);
        let plane = (!fx.filters.is_empty() && own > 1e-6)
            .then(|| invert3(&placed))
            .flatten();
        let (mut dh, mut flat, mut root, mut scale) = (dh, *m, self.root, self.scale);
        if let Some(back) = plane {
            let un = [
                [1.0 / own, 0.0, 0.0],
                [0.0, 1.0 / own, 0.0],
                [0.0, 0.0, 1.0],
            ];
            dh = mul(&dh, &mul(&placed, &un));
            flat = SwfMatrix::from_values([own / k, 0.0, 0.0, own / k, 0.0, 0.0]);
            let to = mul(&back, &rt);
            let (s, t) = (own / k, own * f64::from(SUB));
            root = SwfMatrix::from_values([
                to[0][0] * s,
                to[1][0] * s,
                to[0][1] * s,
                to[1][1] * s,
                to[0][2] * t,
                to[1][2] * t,
            ]);
            scale = own;
        }
        let m = &flat;
        let Some(dinv) = invert3(&dh) else { return };
        // The flat drawing's bounds (device pixels).
        let saved_spread = std::mem::replace(&mut self.nested_spread, 0.0);
        let saved = self.collect.replace(Vec::new());
        let saved_pass = std::mem::replace(&mut self.bounds_pass, true);
        self.timeline(tl, frame, m, cx, depth + 1);
        self.bounds_pass = saved_pass;
        let edges = std::mem::replace(&mut self.collect, saved).unwrap_or_default();
        let nested = std::mem::replace(&mut self.nested_spread, saved_spread);
        if edges.is_empty() {
            return;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for e in &edges {
            let b = e.bounds();
            x0 = x0.min(b.left());
            y0 = y0.min(b.top());
            x1 = x1.max(b.right());
            y1 = y1.max(b.bottom());
        }
        let (x0, y0, x1, y1) = (f64::from(x0), f64::from(y0), f64::from(x1), f64::from(y1));
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        // Nothing is drawn behind the eye.
        if corners
            .iter()
            .any(|&(x, y)| dh[2][0] * x + dh[2][1] * y + dh[2][2] <= 0.0)
        {
            return;
        }
        let seen: Vec<(f64, f64)> = corners.iter().map(|&c| map_h(&dh, c)).collect();
        if let Some(out) = self.collect.as_mut() {
            let mut pb = sk::PathBuilder::new();
            pb.move_to(seen[0].0 as f32, seen[0].1 as f32);
            for s in &seen[1..] {
                pb.line_to(s.0 as f32, s.1 as f32);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                out.push(path);
            }
            return;
        }
        // The flat drawing, in a buffer with room for the filters.
        let pad = if fx.filters.is_empty() && nested == 0.0 {
            2
        } else {
            (4.0 + nested + spread(fx.filters, scale)).ceil() as i32
        };
        let bx0 = x0.floor() as i32 - pad;
        let by0 = y0.floor() as i32 - pad;
        let (w, hgt) = (
            (x1.ceil() as i32 + pad - bx0).clamp(1, 8192),
            (y1.ceil() as i32 + pad - by0).clamp(1, 8192),
        );
        let shifted = SwfMatrix {
            tx: Twips(m.tx.0 - bx0 * SUB),
            ty: Twips(m.ty.0 - by0 * SUB),
            ..*m
        };
        let mut off = vec![0u32; (w * hgt) as usize];
        if let Some(mut canvas) = Canvas::from_argb(&off, w, hgt, self.canvas.aa) {
            let mut dr = Draw {
                doc: self.doc,
                root: SwfMatrix {
                    tx: Twips(root.tx.0 - bx0 * SUB),
                    ty: Twips(root.ty.0 - by0 * SUB),
                    ..root
                },
                r: &mut *self.r,
                canvas: &mut canvas,
                width: w,
                height: hgt,
                clip: None,
                collect: None,
                stall: self.stall,
                guided: None,
                scale,
                nested_spread: 0.0,
                bounds_pass: false,
                moving: None,
                group: None,
                layer_index: None,
                path: self.path.clone(),
                onion_pass: None,
                onion_locked: 256,
                outline: self.outline,
                layer_rgb: self.layer_rgb,
                button_frame: None,
                button_state: None,
                in_layer: self.in_layer || fx.blend == "layer",
                slice: None,
            };
            dr.timeline(tl, frame, &shifted, cx, depth + 1);
            canvas.write_argb(&mut off);
        }
        let mut px: Vec<filters::Px> = off.iter().map(|&v| filters::from_argb(v)).collect();
        filters::apply(fx.filters, &mut px, w as usize, hgt as usize, scale);
        fade(&mut px, group_alpha);
        let ahead = |x: f64, y: f64| dh[2][0] * x + dh[2][1] * y + dh[2][2] > 0.0;
        // Where the buffer is seen; with its edge behind the eye, anywhere.
        let (l, t) = (f64::from(bx0), f64::from(by0));
        let (r, b) = (l + f64::from(w), t + f64::from(hgt));
        let room = [(l, t), (r, t), (r, b), (l, b)];
        let seen: Vec<(f64, f64)> = if room.iter().all(|&(x, y)| ahead(x, y)) {
            room.iter().map(|&c| map_h(&dh, c)).collect()
        } else {
            vec![(0.0, 0.0), (f64::from(self.width), f64::from(self.height))]
        };
        let sample = |x: f64, y: f64| -> filters::Px {
            let (fx, fy) = (x - 0.5, y - 0.5);
            let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
            let (u, v) = ((fx - f64::from(ix)) as f32, (fy - f64::from(iy)) as f32);
            let at = |x: i32, y: i32| -> filters::Px {
                if x < 0 || y < 0 || x >= w || y >= hgt {
                    [0.0; 4]
                } else {
                    px[(y * w + x) as usize]
                }
            };
            let (p00, p10, p01, p11) = (
                at(ix, iy),
                at(ix + 1, iy),
                at(ix, iy + 1),
                at(ix + 1, iy + 1),
            );
            let mut o = [0.0f32; 4];
            for q in 0..4 {
                o[q] = (p00[q] * (1.0 - u) + p10[q] * u) * (1.0 - v)
                    + (p01[q] * (1.0 - u) + p11[q] * u) * v;
            }
            o
        };
        let sx0 = seen
            .iter()
            .map(|s| s.0)
            .fold(f64::MAX, f64::min)
            .floor()
            .max(0.0) as i32;
        let sy0 = seen
            .iter()
            .map(|s| s.1)
            .fold(f64::MAX, f64::min)
            .floor()
            .max(0.0) as i32;
        let sx1 =
            (seen.iter().map(|s| s.0).fold(f64::MIN, f64::max).ceil() as i32 + 1).min(self.width);
        let sy1 =
            (seen.iter().map(|s| s.1).fold(f64::MIN, f64::max).ceil() as i32 + 1).min(self.height);
        for y in sy0..sy1 {
            for x in sx0..sx1 {
                let (u, v) = map_h(&dinv, (f64::from(x) + 0.5, f64::from(y) + 0.5));
                if !ahead(u, v) {
                    continue;
                }
                let src = sample(u - f64::from(bx0), v - f64::from(by0));
                if src[3] > 0.0 {
                    self.put((y * self.width + x) as usize, fx.blend, src);
                }
            }
        }
    }

    /// Draws a shape tween `offset` frames into keyframe `f`: its stored morph, as legacy 5.5 draws
    /// and publishes it, for all the shapes on the keyframes; what else is on them isn't shown
    /// between them. Without a stored morph, a pairing of our own if both ends are one shape.
    fn shape_tween(
        &mut self,
        layer: &ide_model::Layer,
        f: &ide_model::Frame,
        offset: u32,
        mat: &SwfMatrix,
        cx: &Cxform,
    ) -> bool {
        let start = f.index.unwrap_or(0);
        let Some(next) = layer
            .frames
            .iter()
            .flat_map(|l| l.iter())
            .find(|n| n.index.unwrap_or(0) == start + f.duration())
        else {
            return false;
        };
        let one = |fr: &ide_model::Frame| {
            let mut it = fr.elements.iter().flat_map(|l| l.iter());
            match (it.next(), it.next()) {
                (Some(PageElement::Shape(s)), None) => Some(s.clone()),
                _ => None,
            }
        };
        let key = f as *const _ as usize;
        if !self.r.morphs.contains_key(&key) {
            let doc = self.doc;
            let Renderer {
                bitmaps, morphs, ..
            } = &mut *self.r;
            let mut ids = |name: &str| {
                Some((
                    bitmaps.id(doc, name)?,
                    bitmaps::Bitmaps::smoothing(doc, name),
                ))
            };
            let stored = f
                .morph_shape
                .as_ref()
                .and_then(|x| morph::stored(x, f, next, &mut ids));
            let m = match stored {
                Some(d) => rec::DefineMorphShape {
                    id: STORED_MORPH,
                    ..d.morph()
                },
                None => {
                    let (Some(a), Some(b)) = (one(f), one(next)) else {
                        return false;
                    };
                    morph::morph(
                        &shape::define_shape(&a, &mut ids),
                        &shape::define_shape(&b, &mut ids),
                    )
                }
            };
            morphs.insert(key, m);
        }
        // A stored morph's points are the timeline's (through the shape's matrix already).
        let stored = self
            .r
            .morphs
            .get(&key)
            .is_some_and(|d| d.id == STORED_MORPH);
        let m = if stored {
            *mat
        } else {
            match one(f) {
                Some(a) => local(a.matrix.as_ref(), mat),
                None => *mat,
            }
        };
        let t = f64::from(offset) / f64::from(f.duration());
        let ratio = (ide_tween::ease(t, f.acceleration.unwrap_or(0)) * 65535.0).round() as u16;
        let Some(def) = self.r.morphs.get(&key) else {
            return false;
        };
        let shape = morph::at(def, ratio, stored);
        self.paint(&shape, &m, cx);
        true
    }

    /// Draws (or, inside a mask, collects) converted shape `key`; as outlines in the outline
    /// colour when one is set (not while collecting a mask).
    /// Inside a 9-slice instance: a matrix in its symbol's space to device, for what scales
    /// normally. Elsewhere `m` itself.
    fn leaf(&self, m: &SwfMatrix) -> SwfMatrix {
        match &self.slice {
            Some(s) => matrix_concat(m, &s.normal),
            None => *m,
        }
    }

    /// The slicing for instance `i` of `sym` (drawn at `frame`, its matrix to device `m`,
    /// its parent's `parent`), if the symbol has 9-slice guides and the instance scales it.
    #[allow(clippy::too_many_arguments)]
    fn slicing(
        &mut self,
        i: &ide_model::SymbolInstance,
        sym: &SymbolItem,
        tl: &'d Timeline,
        frame: u32,
        parent: &SwfMatrix,
        m: SwfMatrix,
        depth: usize,
    ) -> Option<scale9::Slice> {
        let grid = [
            sym.scale_grid_left?,
            sym.scale_grid_top?,
            sym.scale_grid_right?,
            sym.scale_grid_bottom?,
        ]
        .map(|v| v * 20.0);
        let own = i
            .matrix
            .as_ref()
            .and_then(|w| w.get())
            .map(shape::swf_matrix)?;
        if own.b != 0 || own.c != 0 {
            return None;
        }
        let doc = self.doc;
        let bounds = self
            .r
            .content_box(doc, tl, frame, &SwfMatrix::IDENTITY, depth + 1, false)?;
        scale9::Slice::new(&own, parent, m, bounds, grid)
    }

    /// Draws a converted shape (or primitive) through `mat`, sliced inside a 9-slice
    /// instance.
    fn draw(&mut self, key: usize, mat: &SwfMatrix, cx: &Cxform) {
        let Some(slice) = self.slice else {
            return self.draw_plain(key, mat, cx);
        };
        let Some(base) = self.r.shapes.get(&key) else {
            return;
        };
        let mut def = scale9::slice_def(base, mat, &slice);
        if let Some(color) = self
            .outline
            .filter(|_| self.collect.is_none() || self.bounds_pass)
        {
            def = shape::outline_def(&def, color);
        }
        self.paint(&def, &slice.out, cx);
    }

    /// Draws a converted shape through `mat` as it is.
    /// A compiled clip instance's live preview, drawn as a bitmap at its place; asked for
    /// (`Previews::wanted`) when there is none yet.
    /// Draws a component instance's live preview; false when there is none (yet).
    fn compiled_clip(
        &mut self,
        i: &ide_model::element::SymbolInstance,
        mat: &SwfMatrix,
        cx: &Cxform,
    ) -> bool {
        let key = preview_key(i);
        let video = self
            .r
            .previews
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .video
            .get(&key)
            .cloned();
        if let Some(v) = video {
            let addr = Arc::as_ptr(&v) as usize;
            let id = match self.r.video_ids.get(&key) {
                Some(&(id, a)) if a == addr => id,
                Some(&(id, _)) => {
                    self.r.bitmaps.set(id, v.bitmap.clone());
                    self.r
                        .shapes
                        .remove(&((1usize << (usize::BITS - 1)) | usize::from(id)));
                    self.r.video_ids.insert(key, (id, addr));
                    id
                }
                None => {
                    let id = self.r.bitmaps.add(v.bitmap.clone());
                    self.r.video_ids.insert(key, (id, addr));
                    id
                }
            };
            self.preview_bitmap(i, &v, id, mat, cx);
            return true;
        }
        let preview = {
            let mut p = self.r.previews.lock().unwrap_or_else(|e| e.into_inner());
            match p.done.get(&key) {
                Some(v) => v.clone(),
                None => {
                    if !p.wanted.iter().any(|(k, _)| *k == key) {
                        p.wanted.push((key, i.clone()));
                    }
                    None
                }
            }
        };
        let Some(preview) = preview else {
            return false;
        };
        let id = match self.r.preview_ids.get(&key) {
            Some(&id) => id,
            None => {
                let id = self.r.bitmaps.add(preview.bitmap.clone());
                self.r.preview_ids.insert(key, id);
                id
            }
        };
        self.preview_bitmap(i, &preview, id, mat, cx);
        true
    }

    /// Draws `preview` (bitmap `id`) at instance `i`'s place.
    fn preview_bitmap(
        &mut self,
        i: &ide_model::element::SymbolInstance,
        preview: &Preview,
        id: u16,
        mat: &SwfMatrix,
        cx: &Cxform,
    ) {
        let shape_key = (1usize << (usize::BITS - 1)) | usize::from(id);
        let size = (preview.bitmap.width, preview.bitmap.height);
        self.r
            .shapes
            .entry(shape_key)
            .or_insert_with(|| shape::bitmap_shape(id, size, false));
        let [.., tx, ty] = i
            .matrix
            .as_ref()
            .and_then(|w| w.get())
            .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
        let at = ide_model::geom::Matrix {
            tx: Some(tx + preview.offset.0),
            ty: Some(ty + preview.offset.1),
            ..Default::default()
        };
        let m = self.leaf(&matrix_concat(&shape::swf_matrix(&at), mat));
        self.draw_plain(shape_key, &m, cx);
    }

    fn draw_plain(&mut self, key: usize, mat: &SwfMatrix, cx: &Cxform) {
        let outline = self
            .outline
            .filter(|_| self.collect.is_none() || self.bounds_pass);
        let def = match outline {
            Some(color) => {
                if !self.r.outline_shapes.contains_key(&(key, color)) {
                    let Some(o) = self
                        .r
                        .shapes
                        .get(&key)
                        .map(|d| shape::outline_def(d, color))
                    else {
                        return;
                    };
                    self.r.outline_shapes.insert((key, color), o);
                }
                self.r.outline_shapes.get(&(key, color))
            }
            None => self.r.shapes.get(&key),
        };
        let Some(def) = def else {
            return;
        };
        let p = Painter {
            aa: self.canvas.aa,
            fill_mask: self.r.fill_mask,
            zoom: self.scale,
            bitmaps: &self.r.bitmaps,
        };
        match &mut self.collect {
            Some(out) => p.outlines(def, mat, self.bounds_pass, out),
            None => p.shape(self.canvas, def, mat, cx, self.clip.as_deref()),
        }
    }

    /// Bitmap text: shape `key` (device matrix `m`) rasterised without anti-aliasing on the
    /// stage's pixel grid, then each device pixel takes the stage pixel it lies in. False
    /// (not drawn) when that doesn't apply: collecting outlines, under a mask, outlines
    /// shown, or a view that turns or skews the stage; the caller draws it as usual then.
    fn bitmap_text(&mut self, key: usize, m: &SwfMatrix, cx: &Cxform) -> bool {
        if self.collect.is_some() || self.clip.is_some() || self.outline.is_some() {
            return false;
        }
        let [ra, rb, rc, rd, rtx, rty] = self.root.values();
        if rb.abs() > 1e-9 || rc.abs() > 1e-9 || (ra - rd).abs() > 1e-9 || ra <= 0.0 {
            return false;
        }
        let Some(def) = self.r.shapes.get(&key) else {
            return false;
        };
        let sub = f64::from(SUB);
        // Device units to stage-pixel units (1/SUB stage pixel); device pixels per stage
        // pixel.
        let k = sub / (20.0 * ra);
        let zoom = ra * 20.0 / sub;
        let [a, b, c, d, tx, ty] = m.values();
        let m1 = [a * k, b * k, c * k, d * k, (tx - rtx) * k, (ty - rty) * k];
        let p = Painter {
            aa: false,
            fill_mask: self.r.fill_mask,
            zoom: 1.0,
            bitmaps: &self.r.bitmaps,
        };
        // Its bounds in stage pixels (a text shape keeps none of its own).
        let mut outlines = Vec::new();
        p.outlines(def, &SwfMatrix::from_values(m1), false, &mut outlines);
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for o in &outlines {
            let b = o.bounds();
            x0 = x0.min(f64::from(b.left()));
            y0 = y0.min(f64::from(b.top()));
            x1 = x1.max(f64::from(b.right()));
            y1 = y1.max(f64::from(b.bottom()));
        }
        if x0 >= x1 || y0 >= y1 {
            return false;
        }
        // Device rows and columns the text covers, on the canvas.
        let (ox, oy) = (rtx / sub, rty / sub);
        let dx0 = ((ox + (x0.floor() - 1.0) * zoom).floor() as i32).max(0);
        let dy0 = ((oy + (y0.floor() - 1.0) * zoom).floor() as i32).max(0);
        let dx1 = ((ox + (x1.ceil() + 1.0) * zoom).ceil() as i32).min(self.width);
        let dy1 = ((oy + (y1.ceil() + 1.0) * zoom).ceil() as i32).min(self.height);
        if dx0 >= dx1 || dy0 >= dy1 {
            return true;
        }
        // Only the stage pixels those device pixels show.
        let bx0 = ((f64::from(dx0) - ox) / zoom).floor() as i32;
        let by0 = ((f64::from(dy0) - oy) / zoom).floor() as i32;
        let bx1 = ((f64::from(dx1) - ox) / zoom).ceil() as i32;
        let by1 = ((f64::from(dy1) - oy) / zoom).ceil() as i32;
        let (w, h) = (bx1 - bx0 + 1, by1 - by0 + 1);
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 64 << 20 {
            return false;
        }
        let local = SwfMatrix::from_values([
            m1[0],
            m1[1],
            m1[2],
            m1[3],
            m1[4] - f64::from(bx0) * sub,
            m1[5] - f64::from(by0) * sub,
        ]);
        let Some(mut small) = Canvas::from_argb(&vec![0; (w * h) as usize], w, h, false) else {
            return false;
        };
        p.shape(&mut small, def, &local, cx, None);
        let stride = self.width;
        for y in dy0..dy1 {
            let sy = ((f64::from(y) + 0.5 - oy) / zoom).floor() as i32 - by0;
            if sy < 0 || sy >= h {
                continue;
            }
            for x in dx0..dx1 {
                let sx = ((f64::from(x) + 0.5 - ox) / zoom).floor() as i32 - bx0;
                if sx < 0 || sx >= w {
                    continue;
                }
                let v = small.get((sy * w + sx) as usize);
                if v >> 24 == 0 {
                    continue;
                }
                let i = (y * stride + x) as usize;
                let dst = filters::from_argb(self.canvas.get(i));
                self.canvas.set(
                    i,
                    filters::to_argb(filters::blend("normal", filters::from_argb(v), dst)),
                );
            }
        }
        true
    }

    /// Readability or custom anti-aliased text (see [`aa_text`]): shape `key` (device
    /// matrix `m`) drawn aliased on a grid of up to 8 × 8 samples a device pixel, each
    /// device pixel's coverage then taken from its signed distance to the glyphs, offset by
    /// `t` stage pixels and steepened by `s`, in the colour of the samples it (or a
    /// neighbour) covers. False (not drawn) when collecting outlines, under a mask, with
    /// outlines shown, or too large; the caller draws it as usual then.
    fn distance_text(&mut self, key: usize, m: &SwfMatrix, cx: &Cxform, t: f64, s: f64) -> bool {
        if self.collect.is_some() || self.clip.is_some() || self.outline.is_some() {
            return false;
        }
        let Some(def) = self.r.shapes.get(&key) else {
            return false;
        };
        let sub = f64::from(SUB);
        let [ra, rb, ..] = self.root.values();
        // Stage pixels to device pixels.
        let zoom = ra.hypot(rb) * 20.0 / sub;
        let off = t * zoom;
        let p = Painter {
            aa: false,
            fill_mask: self.r.fill_mask,
            zoom: self.scale,
            bitmaps: &self.r.bitmaps,
        };
        let mut outlines = Vec::new();
        p.outlines(def, m, false, &mut outlines);
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for o in &outlines {
            let b = o.bounds();
            x0 = x0.min(f64::from(b.left()));
            y0 = y0.min(f64::from(b.top()));
            x1 = x1.max(f64::from(b.right()));
            y1 = y1.max(f64::from(b.bottom()));
        }
        if x0 >= x1 || y0 >= y1 {
            return false;
        }
        let margin = off.max(0.0) + 0.5 / s + 2.0;
        let dx0 = ((x0 - margin).floor() as i32).max(0);
        let dy0 = ((y0 - margin).floor() as i32).max(0);
        let dx1 = ((x1 + margin).ceil() as i32).min(self.width);
        let dy1 = ((y1 + margin).ceil() as i32).min(self.height);
        if dx0 >= dx1 || dy0 >= dy1 {
            return true;
        }
        let (w, h) = ((dx1 - dx0) as usize, (dy1 - dy0) as usize);
        let [a, b, c, d, tx, ty] = m.values();
        // Whole device pixels the text has moved by don't change it.
        let (ix, iy) = ((tx / sub).floor() as i32, (ty / sub).floor() as i32);
        let ck = aa_text::Key {
            shape: key,
            matrix: [
                a,
                b,
                c,
                d,
                tx / sub - f64::from(ix),
                ty / sub - f64::from(iy),
            ]
            .map(f64::to_bits),
            cx: (cx.mult, cx.add),
            params: [t.to_bits(), s.to_bits(), zoom.to_bits()],
            area: [dx0 - ix, dy0 - iy, w as i32, h as i32],
        };
        if !self.r.aa_texts.contains_key(&ck) {
            let Some(drawn) = aa_text::draw(
                &p,
                def,
                [
                    a,
                    b,
                    c,
                    d,
                    tx - f64::from(dx0) * sub,
                    ty - f64::from(dy0) * sub,
                ],
                cx,
                w,
                h,
                off,
                s,
                self.scale,
            ) else {
                return false;
            };
            if self.r.aa_texts.len() >= 256 {
                self.r.aa_texts.clear();
            }
            self.r.aa_texts.insert(ck.clone(), drawn);
        }
        let drawn = &self.r.aa_texts[&ck];
        let stride = self.width as usize;
        for y in 0..h {
            for x in 0..w {
                let v = drawn.px[y * w + x];
                if v >> 24 == 0 {
                    continue;
                }
                let i = (dy0 as usize + y) * stride + dx0 as usize + x;
                let dst = filters::from_argb(self.canvas.get(i));
                self.canvas.set(
                    i,
                    filters::to_argb(filters::blend("normal", filters::from_argb(v), dst)),
                );
            }
        }
        true
    }

    /// Draws `def` through `mat` (or collects its outlines).
    fn paint(&mut self, def: &DefineShape, mat: &SwfMatrix, cx: &Cxform) {
        let p = Painter {
            aa: self.canvas.aa,
            fill_mask: self.r.fill_mask,
            zoom: self.scale,
            bitmaps: &self.r.bitmaps,
        };
        match &mut self.collect {
            Some(out) => p.outlines(def, mat, self.bounds_pass, out),
            None => p.shape(self.canvas, def, mat, cx, self.clip.as_deref()),
        }
    }
}

/// A layer's outline colour (`color`, `#RRGGBB`) as 0xRRGGBB; legacy 5.5's default is black.
fn layer_color(l: &ide_model::Layer) -> u32 {
    l.color
        .as_deref()
        .and_then(|c| c.strip_prefix('#'))
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .unwrap_or(0)
}

/// What an instance drawn into its own buffer gets: its filters and blend mode.
struct Effects<'a> {
    filters: &'a [&'a ide_model::style::Filter],
    blend: &'a str,
}

/// What is drawn into a buffer of its own.
enum Content<'c, 'd> {
    /// A symbol's timeline, and its frame.
    Timeline(&'d Timeline, u32),
    /// A text field, placed by its own matrix too.
    Text(&'c ide_model::Text, std::sync::Arc<fonts::FontDb>),
}

/// With a blend mode other than normal, an instance's alpha applies to it as a whole (legacy 5.5's
/// "layer"), not to each part: the colours without it, and it.
fn apart(cx: &Cxform, blend: &str) -> (Cxform, Option<(i32, i32)>) {
    if blend == "normal" {
        return (*cx, None);
    }
    let mut whole = *cx;
    let a = (whole.mult[3], whole.add[3]);
    whole.mult[3] = 256;
    whole.add[3] = 0;
    (whole, Some(a))
}

/// The alpha [`apart`] took off, on the drawn pixels.
fn fade(px: &mut [filters::Px], alpha: Option<(i32, i32)>) {
    let Some((m, a)) = alpha else { return };
    for p in px {
        if p[3] > 0.0 {
            let na = (p[3] * m as f32 / 256.0 + a as f32 / 255.0).clamp(0.0, 1.0);
            let k = na / p[3];
            *p = [p[0] * k, p[1] * k, p[2] * k, na];
        }
    }
}

/// How far `filters` spread an object, in device pixels.
fn spread(filters: &[&ide_model::style::Filter], scale: f64) -> f64 {
    filters
        .iter()
        .map(|f| {
            let q = f64::from(f.quality.unwrap_or(1).clamp(1, 15));
            let blur = f.blur_x.unwrap_or(5.0).max(f.blur_y.unwrap_or(5.0));
            (blur * q / 2.0 + f.distance.unwrap_or(0.0).abs() + 1.0) * scale
        })
        .sum()
}

/// An element's own matrix (identity for one without).
fn element_matrix(e: &PageElement) -> [f64; 6] {
    let slot = match e {
        PageElement::Shape(s) => &s.matrix,
        PageElement::Group(g) => &g.matrix,
        PageElement::SymbolInstance(i) => &i.matrix,
        PageElement::BitmapInstance(b) => &b.matrix,
        PageElement::Video(v) => &v.matrix,
        PageElement::Text(t) => &t.matrix,
        PageElement::Primitive(p) => &p.matrix,
    };
    slot.as_ref()
        .and_then(|w| w.get())
        .map_or(IDENTITY, |m| m.values())
}

/// `p` after `q` (affine matrices `[a, b, c, d, tx, ty]`).
fn matrix_mul(p: [f64; 6], q: [f64; 6]) -> [f64; 6] {
    [
        p[0] * q[0] + p[2] * q[1],
        p[1] * q[0] + p[3] * q[1],
        p[0] * q[2] + p[2] * q[3],
        p[1] * q[2] + p[3] * q[3],
        p[0] * q[4] + p[2] * q[5] + p[4],
        p[1] * q[4] + p[3] * q[5] + p[5],
    ]
}

fn invert(m: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, tx, ty] = m;
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return IDENTITY;
    }
    let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
    [ia, ib, ic, id, -(ia * tx + ic * ty), -(ib * tx + id * ty)]
}

fn apply(m: [f64; 6], (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// A primitive's shape with its own matrix put into the outline and fills: legacy 5.5 draws a
/// scaled, skewed or rotated primitive with its stroke as wide as it says, as it publishes it.
fn primitive_placed(def: &DefineShape, p: &ide_model::Primitive) -> DefineShape {
    match p.matrix.as_ref().and_then(|w| w.get()) {
        Some(m) => {
            let m = shape::swf_matrix(m);
            shape::transformed(def, [m.a, m.b, m.c, m.d, m.tx.0, m.ty.0])
        }
        None => def.clone(),
    }
}

fn local(
    m: Option<&ide_model::node::Wrapped<ide_model::geom::Matrix>>,
    parent: &SwfMatrix,
) -> SwfMatrix {
    match m.and_then(|w| w.get()) {
        Some(m) => matrix_concat(&shape::swf_matrix(m), parent),
        None => *parent,
    }
}

/// Where a timeline is `ticks` frames after it started playing, as published: it advances
/// one frame per tick and loops, but stays on a frame whose script calls `stop()` (a static
/// approximation of what the scripts do). Returns the frame and how many ticks it has spent
/// stopped there.
pub fn played(tl: &Timeline, ticks: u32) -> (u32, u32) {
    let n = tl.frame_count().max(1);
    let stops: Vec<u32> = tl
        .layers
        .iter()
        .flat_map(|l| l.iter())
        .flat_map(|l| l.frames.iter().flat_map(|f| f.iter()))
        .filter(|f| f.script().is_some_and(|s| calls_stop(&s)))
        .map(|f| f.index.unwrap_or(0))
        .collect();
    let mut f = 0;
    for t in 0..ticks {
        if stops.contains(&f) {
            return (f, ticks - t);
        }
        f = (f + 1) % n;
    }
    (f, 0)
}

/// The frame of [`played`].
pub fn played_frame(tl: &Timeline, ticks: u32) -> u32 {
    played(tl, ticks).0
}

/// Whether a frame script stops its own timeline (`stop()` or `this.stop()`, not
/// `other.stop()`).
fn calls_stop(script: &str) -> bool {
    script.match_indices("stop").any(|(i, _)| {
        let before = script[..i].trim_end();
        let after = script[i + 4..].trim_start();
        after.starts_with('(')
            && (!before.ends_with('.') || before.ends_with("this."))
            && !before.ends_with(|c: char| c.is_alphanumeric() || c == '_')
    })
}

/// The frame a graphic symbol instance shows `offset` frames into its keyframe span.
pub fn graphic_frame(i: &ide_model::SymbolInstance, offset: u32, count: u32) -> u32 {
    let first = i.first_frame.unwrap_or(0);
    let count = count.max(1);
    match i.loop_mode.as_deref() {
        Some("single frame") => first.min(count - 1),
        Some("play once") => (first + offset).min(count - 1),
        _ => (first + offset) % count,
    }
}

/// An XFL colour effect as the player's colour transform.
pub fn cxform(t: &ColorTransform) -> Cxform {
    cxform_from_terms(&color_terms(Some(t)))
}

/// The player's colour transform for eight colour terms.
pub fn cxform_from_terms(v: &[f64; 8]) -> Cxform {
    let m = |x: f64| (x * 256.0).round() as i32;
    let a = |x: f64| x.round() as i32;
    Cxform {
        mult: [m(v[0]), m(v[1]), m(v[2]), m(v[3])],
        add: [a(v[4]), a(v[5]), a(v[6]), a(v[7])],
    }
}

/// A compiled clip instance's box in its own coordinates (pixels): its item's movie rectangle, as
/// legacy 5.5 sizes a component.
pub fn compiled_clip_rect(
    doc: &Document,
    i: &ide_model::element::SymbolInstance,
) -> Option<(f64, f64, f64, f64)> {
    doc.compiled_clip_rect(i.library_item_name.as_deref()?)
}
