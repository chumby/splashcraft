//! Document edits (PLAN §4 `ide-command`).
//!
//! Every change to a document is a [`Command`]. Applying one returns its inverse, so undo is
//! exact without snapshots of the document (whose bitmap and sound data can be large).
//! [`History`] keeps the done and undone steps with their labels for the History panel.
//!
//! Values are kept the way legacy 5.5 stores them: translations in whole twips, matrix scales and
//! skews in 16.16 fixed point.

use ide_model::geom::Matrix;
use ide_model::node::Wrapped;
use ide_model::{Document, PageElement, Timeline, TimelineRef};
use std::collections::HashMap;

/// Where an element lives: a timeline, a layer (in list order, top first), a keyframe (in
/// the layer's frame list order), and the element's index in the frame, then in nested
/// groups. Indices count every element, including kinds the model keeps as XML, so they
/// match JSFL's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ElementPath {
    pub timeline: TimelineRef,
    pub layer: usize,
    pub keyframe: usize,
    pub element: Vec<usize>,
}

impl ElementPath {
    /// The list the element is in: its keyframe, inside the groups its path goes through.
    pub fn frame(&self) -> FramePath {
        FramePath {
            timeline: self.timeline.clone(),
            layer: self.layer,
            keyframe: self.keyframe,
            group: self.element[..self.element.len().saturating_sub(1)].to_vec(),
        }
    }
}

/// A keyframe: a timeline, a layer (list order) and the keyframe (the layer's frame list
/// order).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FramePath {
    pub timeline: TimelineRef,
    pub layer: usize,
    pub keyframe: usize,
    /// Inside a group being edited: the group's indices, outermost first, from the keyframe's list;
    /// its members are then the list. Empty: the keyframe's own list.
    pub group: Vec<usize>,
}

/// The document's own settings (Modify ▸ Document).
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentSettings {
    pub width: f64,
    pub height: f64,
    pub frame_rate: f64,
    /// `#RRGGBB`.
    pub background_color: String,
    /// Ruler units: an index into `ide_model::document::RULER_UNITS`.
    pub ruler_units: usize,
    /// Auto-Save, and its interval in minutes.
    pub auto_save: bool,
    pub auto_save_minutes: u32,
}

impl DocumentSettings {
    /// The document's settings as they are.
    pub fn of(d: &ide_model::DomDocument) -> Self {
        Self {
            width: d.width(),
            height: d.height(),
            frame_rate: d.frame_rate(),
            background_color: d.background_color().to_owned(),
            ruler_units: d.ruler_units(),
            auto_save: d.auto_save_enabled == Some(true),
            auto_save_minutes: d.auto_save_minutes(),
        }
    }
}

/// View ▸ Grid and View ▸ Snapping settings, kept in the document as legacy 5.5 keeps them.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewSettings {
    pub grid_visible: bool,
    pub grid_snap: bool,
    /// Pixels, horizontal and vertical.
    pub grid_spacing: (f64, f64),
    /// `#RRGGBB`.
    pub grid_color: String,
    pub objects_snap: bool,
    pub pixel_snap: bool,
    /// View ▸ Rulers, View ▸ Guides ▸ Show Guides and Snap to Guides.
    pub rulers: bool,
    pub guides_visible: bool,
    pub guides_snap: bool,
    /// View ▸ Guides ▸ Lock Guides: guides can't be dragged.
    pub guides_locked: bool,
    /// Edit Guides…: the guides' colour (`#RRGGBB`) and snap accuracy ("Must be close",
    /// "Normal", "Can be distant").
    pub guides_color: String,
    pub guides_accuracy: String,
    /// Edit Grid…'s Snap accuracy as saved: "Must be close", "Normal", "Can be distant", "Always
    /// snap".
    pub grid_accuracy: String,
    /// View ▸ Snapping ▸ Snap Align (on unless `snapAlign="false"`) and Edit Snapping…'s
    /// advanced settings: centre alignment (horizontal, vertical), stage border, object
    /// spacing (horizontal, vertical), in pixels.
    pub snap_align: bool,
    pub snap_align_center: (bool, bool),
    pub snap_align_border: f64,
    pub snap_align_spacing: (f64, f64),
}

/// The guides' colour when the document doesn't set one.
pub const GUIDES_COLOR: &str = "#58FFFF";

impl ViewSettings {
    pub fn of(doc: &Document) -> Self {
        let d = &doc.dom;
        Self {
            grid_visible: d.grid_visible == Some(true),
            grid_snap: d.grid_snap_to == Some(true),
            grid_spacing: d.grid_spacing(),
            grid_color: d.grid_color().to_owned(),
            objects_snap: d.objects_snap(),
            pixel_snap: d.pixel_snap == Some(true),
            rulers: d.ruler_visible == Some(true),
            guides_visible: d.guides_visible != Some(false),
            guides_snap: d.guides_snap_to != Some(false),
            guides_locked: d.guides_locked == Some(true),
            guides_color: d
                .guides_color
                .clone()
                .unwrap_or_else(|| GUIDES_COLOR.to_owned()),
            guides_accuracy: d
                .guides_snap_accuracy
                .clone()
                .unwrap_or_else(|| "Normal".to_owned()),
            grid_accuracy: d
                .grid_snap_accuracy
                .clone()
                .unwrap_or_else(|| "Normal".to_owned()),
            snap_align: d.snap_align != Some(false),
            snap_align_center: (
                d.snap_align_horizontal_center == Some(true),
                d.snap_align_vertical_center == Some(true),
            ),
            snap_align_border: d.snap_align_border_spacing.unwrap_or(0.0),
            snap_align_spacing: (
                d.snap_align_horizontal_spacing.unwrap_or(0.0),
                d.snap_align_vertical_spacing.unwrap_or(0.0),
            ),
        }
    }
}

/// A whole document held by [`Command::ReplaceDocument`] (shared; equal when it is the same
/// one).
#[derive(Debug, Clone)]
pub struct WholeDocument(pub std::sync::Arc<Document>);

impl PartialEq for WholeDocument {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Moves an element (and, for groups, its members) by `dx`, `dy` pixels.
    Translate {
        path: ElementPath,
        dx: f64,
        dy: f64,
    },
    /// Sets an element's matrix (`a b c d tx ty`; translation in pixels). Not for groups or
    /// merge-drawing shapes, whose content is positioned directly.
    SetMatrix {
        path: ElementPath,
        matrix: [f64; 6],
    },
    /// Transforms an element by `by` (`a b c d tx ty`, in its parent's pixels), as the Free
    /// Transform tool does. As legacy 5.5 does it: elements with a matrix get `by` composed into
    /// it; a group gets it on its own matrix and on each member's (raw shapes in a group take a
    /// matrix too); a raw shape on a frame has its edges and fill matrices transformed (stroke
    /// weights stay).
    Transform {
        path: ElementPath,
        by: [f64; 6],
    },
    /// Puts back an element as it was (the inverse of [`Command::Transform`]).
    Replace {
        path: ElementPath,
        element: Box<PageElement>,
    },
    SetDocument(DocumentSettings),
    /// The Library's Runtime Shared Library URL… (`sharedLibraryURL`; `None` or empty
    /// removes it).
    SetSharedLibraryUrl(Option<String>),
    /// The 3D perspective: `viewAngle3D` (as written) and the vanishing point (`None`: the
    /// default, not written).
    SetPerspective {
        angle: Option<String>,
        vanishing: (Option<f64>, Option<f64>),
    },
    /// Replaces a keyframe's elements (drawing edits the frame's shape this way; the
    /// inverse puts the old list back exactly).
    SetElements {
        frame: FramePath,
        elements: Option<ide_model::List<PageElement>>,
    },
    /// Replaces the library's item list (`DOMDocument.xml` `<media>`) and sets or removes
    /// package files (`bin/*.dat`), as importing does; the inverse puts both back.
    SetLibrary {
        media: Option<ide_model::List<ide_model::LibItem>>,
        files: Vec<(String, Option<ide_model::Shared<Vec<u8>>>)>,
    },
    /// Sets (or with `None` removes) a `DOMDocument` child the model keeps as XML (such as
    /// `swatchLists`), with its position among the children; the inverse puts the old back.
    SetDocumentChild {
        name: String,
        child: Option<(usize, ide_xfl::xml::Element)>,
    },
    /// Replaces the `DOMDocument.xml` `<symbols>` list and sets or removes symbol files
    /// (`LIBRARY/<name>.xml`), as Convert to Symbol does; the inverse puts both back.
    SetSymbols {
        includes: Option<ide_model::List<ide_model::Include>>,
        files: Vec<(String, Option<ide_model::Shared<ide_model::SymbolFile>>)>,
    },
    /// Replaces the library's `<folders>` list; the inverse puts the old one back.
    SetFolders(Option<ide_model::List<ide_model::LibItem>>),
    /// Replaces the library's `<fonts>` list (font symbols); the inverse puts the old one
    /// back.
    SetFonts(Option<ide_model::List<ide_model::LibItem>>),
    /// The scenes, the current scene and the next scene number ([`scene`]).
    SetScenes(scene::Scenes),
    /// The document's accessibility settings ([`accessibility`]).
    SetAccessibility(Box<accessibility::DocAccess>),
    /// Replaces a timeline's layers (as Distribute to Layers does); the inverse puts the
    /// old list back.
    SetLayers {
        timeline: TimelineRef,
        layers: Option<ide_model::List<ide_model::Layer>>,
    },
    /// Sets the grid and snapping settings (legacy 5.5 writes only what differs from its defaults);
    /// the inverse puts the old ones back.
    SetView(ViewSettings),
    /// Sets a timeline's ruler guides (its `guides` attribute); the inverse puts the old
    /// ones back.
    SetGuides {
        timeline: TimelineRef,
        guides: Vec<ide_model::Guide>,
    },
    /// Sets a timeline's saved playhead (its `currentFrame` attribute; `None` or 0: the
    /// first frame, left out); the inverse puts the old one back.
    SetCurrentFrame {
        timeline: TimelineRef,
        frame: Option<u32>,
    },
    /// Sets a scene's data bindings ([`databinding`]): its `hrefDataBindingsFile` and that
    /// `bin/` file's bytes (`None`: none, both removed); the inverse puts the old ones back.
    SetBindings {
        timeline: TimelineRef,
        file: Option<(String, ide_model::Shared<Vec<u8>>)>,
    },
    /// Several commands as one step.
    Batch(Vec<Command>),
    /// The whole document replaced (a script's edits, PLAN §12a); the inverse puts the old
    /// one back.
    ReplaceDocument(WholeDocument),
    /// Strings ▸ Settings: the document's languages; the inverse puts the old ones back.
    SetLanguages(Box<strings::Languages>),
    /// `PublishSettings.xml` replaced (JSFL's profile methods, `setPlayerVersion`,
    /// `asVersion`); the inverse puts the old one back.
    SetPublishSettings(Option<Box<ide_xfl::xml::XmlDoc>>),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("no such timeline")]
    NoTimeline,
    #[error("no such element")]
    NoElement,
    #[error("this element has no matrix")]
    NoMatrix,
    #[error("this kind of element can't be edited yet")]
    Unsupported,
    #[error("enter a name without \"/\"")]
    BadName,
    #[error("a library item already has that name")]
    NameTaken,
    #[error("no such symbol")]
    NoSymbol,
    #[error("no such folder")]
    NoFolder,
    #[error("a folder can't go into itself")]
    IntoItself,
    #[error("a timeline can have 65,535 frames at most")]
    TooLong,
    #[error("the symbol has no source file")]
    NoSource,
    /// Legacy 5.5's message when another item exports or imports the same identifier.
    #[error("You must specify a unique identifier to export or import this symbol.")]
    IdentifierTaken,
    /// Legacy 5.5's message.
    #[error("You cannot place a symbol inside itself.")]
    Nested,
}

thread_local! {
    /// While a change is being put back: nothing is refused then, or a damaged file's own
    /// self-holding symbol couldn't come back with Undo.
    static RESTORING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`apply`] for Undo, Redo and rolling back.
fn restore(doc: &mut Document, cmd: &Command) -> Result<Command, Error> {
    let was = RESTORING.replace(true);
    let r = apply(doc, cmd);
    RESTORING.set(was);
    r
}

/// Undo or Redo: `cmd` done, after `last` was. What changed since without steps stays when it
/// puts a whole document back ([`unstepped`]). `false`: it failed.
fn put_back(doc: &mut Document, cmd: &Command, last: &Command) -> bool {
    let Some(was) = unstepped::whole(last) else {
        return restore(doc, cmd).is_ok();
    };
    let now = doc.clone();
    if restore(doc, cmd).is_err() {
        return false;
    }
    unstepped::keep(was, &now, doc);
    true
}

/// After a command was applied to `timeline`, with `undo` undoing it: refused, and undone, when
/// the timeline is a symbol's and an item new there (not in `before`) is or holds the symbol.
fn refuse_nested(
    doc: &mut Document,
    timeline: &TimelineRef,
    before: &std::collections::BTreeSet<String>,
    now: std::collections::BTreeSet<String>,
    undo: Command,
) -> Result<Command, Error> {
    let TimelineRef::Symbol(into) = timeline else {
        return Ok(undo);
    };
    if RESTORING.get() {
        return Ok(undo);
    }
    let new: Vec<String> = now.difference(before).cloned().collect();
    if new.is_empty() || !ide_model::nest::holds(doc, new, into) {
        return Ok(undo);
    }
    restore(doc, &undo)?;
    Err(Error::Nested)
}

/// The items the instances in a list of elements show.
fn items_of<'a>(
    list: impl IntoIterator<Item = &'a PageElement>,
) -> std::collections::BTreeSet<String> {
    let mut out = Default::default();
    for e in list {
        ide_model::nest::items_in(e, &mut out);
    }
    out
}

/// Rounds to whole twips.
fn twips(px: f64) -> f64 {
    (px * 20.0).round() / 20.0
}

/// Rounds to 16.16 fixed point, then to the 15 significant digits legacy 5.5 writes
/// (`0.707107543945312` for 46341/65536).
fn fixed(v: f64) -> f64 {
    let q = (v * 65536.0).round() / 65536.0;
    format!("{q:.14e}").parse().unwrap_or(q)
}

fn frame_mut<'a>(
    doc: &'a mut Document,
    path: &FramePath,
) -> Result<&'a mut ide_model::Frame, Error> {
    let tl: &mut Timeline = doc.timeline_mut(&path.timeline).ok_or(Error::NoTimeline)?;
    tl.layers
        .as_mut()
        .and_then(|l| l.iter_mut().nth(path.layer))
        .and_then(|l| l.frames.as_mut())
        .and_then(|f| f.iter_mut().nth(path.keyframe))
        .ok_or(Error::NoElement)
}

/// A keyframe's element list (an empty one if it has none).
pub fn frame_elements(doc: &Document, path: &FramePath) -> Option<ide_model::List<PageElement>> {
    let f = frame_ref(doc, path)?;
    Some(
        f.elements
            .clone()
            .unwrap_or_else(|| ide_model::List::new("elements")),
    )
}

/// The keyframe at `path`.
pub fn frame_ref_pub<'a>(doc: &'a Document, path: &FramePath) -> Option<&'a ide_model::Frame> {
    keyframe_ref(doc, path)
}

pub(crate) fn keyframe_ref<'a>(
    doc: &'a Document,
    path: &FramePath,
) -> Option<&'a ide_model::Frame> {
    doc.timeline(&path.timeline)?
        .layers
        .as_ref()?
        .iter()
        .nth(path.layer)?
        .frames
        .as_ref()?
        .iter()
        .nth(path.keyframe)
}

/// The element list at `path`: the keyframe's, or the members of the group its `group`
/// names. `Some(None)`: a keyframe without elements.
pub fn list_ref<'a>(
    doc: &'a Document,
    path: &FramePath,
) -> Option<Option<&'a ide_model::List<PageElement>>> {
    let mut list = keyframe_ref(doc, path)?.elements.as_ref();
    for &g in &path.group {
        match list?.items.get(g)? {
            ide_model::Item::Typed(PageElement::Group(grp)) => list = grp.members.as_ref(),
            _ => return None,
        }
    }
    Some(list)
}

/// The elements at `path` (see [`list_ref`]), copied.
struct Listed {
    elements: Option<ide_model::List<PageElement>>,
}

fn frame_ref(doc: &Document, path: &FramePath) -> Option<Listed> {
    list_ref(doc, path).map(|l| Listed {
        elements: l.cloned(),
    })
}

/// The element list slot at `path` (see [`list_ref`]), to change.
fn list_mut<'a>(
    doc: &'a mut Document,
    path: &FramePath,
) -> Result<&'a mut Option<ide_model::List<PageElement>>, Error> {
    let mut list = &mut frame_mut(doc, path)?.elements;
    for &g in &path.group {
        match list.as_mut().and_then(|l| l.items.get_mut(g)) {
            Some(ide_model::Item::Typed(PageElement::Group(grp))) => list = &mut grp.members,
            _ => return Err(Error::NoElement),
        }
    }
    Ok(list)
}

/// The frame's merge-drawing shape (not a drawing object, not floating): its index among
/// the frame's items.
fn merge_shape(list: &ide_model::List<PageElement>) -> Option<usize> {
    list.items.iter().position(|it| {
        matches!(it, ide_model::Item::Typed(PageElement::Shape(s))
            if s.is_drawing_object != Some(true) && s.is_floating != Some(true))
    })
}

/// The frame's merge shape and its map (a stored matrix baked into the edges).
pub(crate) fn merge_state(
    doc: &Document,
    frame: &FramePath,
) -> Result<
    (
        ide_model::List<PageElement>,
        Option<usize>,
        ide_model::Shape,
        ide_geom::Map,
    ),
    Error,
> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let list = f
        .elements
        .clone()
        .unwrap_or_else(|| ide_model::List::new("elements"));
    let at = merge_shape(&list);
    let mut shape = match at.map(|i| &list.items[i]) {
        Some(ide_model::Item::Typed(PageElement::Shape(s))) => s.clone(),
        _ => ide_model::Shape::default(),
    };
    let mut map = ide_geom::xfl::from_shape(&shape);
    if let Some(m) = shape
        .matrix
        .take()
        .and_then(|w| w.get().map(Matrix::values))
    {
        let m = [m[0], m[1], m[2], m[3], m[4] * 20.0, m[5] * 20.0];
        map = ide_geom::ops::transform(&map, m);
    }
    Ok((list, at, shape, map))
}

/// The frame's elements with the merge shape set to `shape` holding `map` (added at the
/// bottom if there was none, removed if it is empty).
fn with_shape(
    mut list: ide_model::List<PageElement>,
    at: Option<usize>,
    mut shape: ide_model::Shape,
    map: &ide_geom::Map,
) -> Option<ide_model::List<PageElement>> {
    ide_geom::xfl::store(&mut shape, map);
    let item = ide_model::Item::Typed(PageElement::Shape(shape));
    match (at, map.edges.is_empty()) {
        (Some(i), false) => list.items[i] = item,
        (Some(i), true) => {
            list.items.remove(i);
        }
        (None, false) => list.items.insert(0, item),
        (None, true) => {}
    }
    Some(list)
}

/// Why a file can't be imported.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("not a PNG or JPEG file")]
    Format,
    #[error("not a WAV, AIFF or MP3 file")]
    SoundFormat,
    #[error("not an FLV file with video")]
    VideoFormat,
    #[error("can't read the image: {0}")]
    Decode(String),
    #[error("can't read the sound: {0}")]
    SoundDecode(String),
    #[error("the image is too large ({0} × {1}; at most 2880 × 2880)")]
    TooLarge(u32, u32),
    /// A SWF published with Protect from import and no password, or whose password wasn't given.
    #[error("This file has been protected by its author and cannot be imported.")]
    Protected,
    /// A SWF protected with a password: [`swf_import::import_swf`] needs it.
    #[error("Import Password Required")]
    PasswordRequired,
    /// The password given for a protected SWF is wrong.
    #[error("Invalid Entry - Password required")]
    WrongPassword,
    #[error("{0}")]
    Edit(#[from] Error),
}

/// File ▸ Import of vector artwork (an SVG's drawing objects, `elements`, from file
/// `source`): with `to_stage`, a group of them on top of that keyframe (returns an empty
/// name); otherwise a graphic symbol named after the file (made unique) holding them on
/// one layer (returns its name). `bitmaps` (a name the elements use, a PNG or JPEG file)
/// go into the library as imported bitmaps named "<file> <name>", the elements' references
/// renamed to match; one that can't be imported is left out with its elements (a note).
/// `now`: Unix seconds, for the library items. One step.
pub fn import_vector(
    doc: &Document,
    source: &str,
    elements: Vec<PageElement>,
    bitmaps: &[(String, Vec<u8>)],
    clips: Vec<VectorClip>,
    now: u64,
    to_stage: Option<&FramePath>,
) -> Result<(Command, String, Vec<String>), Error> {
    use ide_model::{Item, List};
    let file = source.rsplit(['/', '\\']).next().unwrap_or(source);
    let stem = file
        .rsplit_once('.')
        .map_or(file, |(s, _)| s)
        .replace('/', "_");
    let stem = if stem.trim().is_empty() {
        "Imported"
    } else {
        stem.trim()
    };
    // The bitmaps first, on a working copy so their names come out unique.
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    let mut notes = Vec::new();
    let mut names: HashMap<String, Option<String>> = HashMap::new();
    for (name, bytes) in bitmaps {
        match import_bitmap(&work, &format!("{stem} {name}"), bytes, now, None) {
            Ok((c, real)) => {
                apply(&mut work, &c)?;
                cmds.push(c);
                names.insert(name.clone(), Some(real));
            }
            Err(e) => {
                notes.push(format!("{name}: {e}; left out."));
                names.insert(name.clone(), None);
            }
        }
    }
    // Clips (inner ones first): a movie clip each, named after the file.
    let mut placed: HashMap<String, (String, &VectorClip)> = HashMap::new();
    let mut k = 1;
    for clip in &clips {
        let mut list = List::new("elements");
        for mut e in clip.elements.clone() {
            if rename_bitmaps(&mut e, &names) {
                place_clips(&mut e, &placed);
                list.items.push(Item::Typed(e));
            }
        }
        if list.items.is_empty() {
            continue;
        }
        let name = loop {
            let n = format!("{stem} clip {k}");
            k += 1;
            if !symbol::name_taken(&work, &n) {
                break n;
            }
        };
        let id = symbol::item_id(&work, now);
        let mut file = symbol::symbol_file(&name, symbol::Kind::MovieClip, &id, now, list);
        if let Some(t) = file
            .item
            .timeline
            .as_mut()
            .and_then(|l| l.iter_mut().next())
        {
            t.name = Some(name.clone());
        }
        let c = symbol::add_symbol(&work, &name, symbol::Kind::MovieClip, id, now, file);
        apply(&mut work, &c)?;
        cmds.push(c);
        placed.insert(clip.id.clone(), (name, clip));
    }
    let elements: Vec<PageElement> = elements
        .into_iter()
        .filter_map(|mut e| {
            place_clips(&mut e, &placed);
            rename_bitmaps(&mut e, &names).then_some(e)
        })
        .collect();
    if elements.is_empty() {
        return Err(Error::NoElement);
    }
    let doc = &work;
    let mut members = List::new("members");
    for e in elements {
        members.items.push(Item::Typed(e));
    }
    if let Some(frame) = to_stage {
        let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
        let mut list = f.elements.clone().unwrap_or_else(|| List::new("elements"));
        list.items
            .push(Item::Typed(PageElement::Group(ide_model::Group {
                members: Some(members),
                ..Default::default()
            })));
        cmds.push(Command::SetElements {
            frame: frame.clone(),
            elements: Some(list),
        });
        return Ok((Command::Batch(cmds), String::new(), notes));
    }
    let name = if symbol::name_taken(doc, stem) {
        (2..)
            .map(|k| format!("{stem} {k}"))
            .find(|n| !symbol::name_taken(doc, n))
            .unwrap_or_default()
    } else {
        stem.to_owned()
    };
    let id = symbol::item_id(doc, now);
    let mut elements = List::new("elements");
    elements.items = members.items;
    let mut file = symbol::symbol_file(&name, symbol::Kind::Graphic, &id, now, elements);
    if let Some(t) = file
        .item
        .timeline
        .as_mut()
        .and_then(|l| l.iter_mut().next())
    {
        t.name = Some(name.clone());
    }
    cmds.push(symbol::add_symbol(
        doc,
        &name,
        symbol::Kind::Graphic,
        id,
        now,
        file,
    ));
    Ok((Command::Batch(cmds), name, notes))
}

/// A group of an imported vector file drawn through a movie clip, for a blend mode or
/// filters (SVG's `mix-blend-mode`, `filter`): its elements (stage pixels), the instances
/// of it among the other elements naming it by `id`.
#[derive(Debug, Clone, Default)]
pub struct VectorClip {
    pub id: String,
    pub elements: Vec<PageElement>,
    /// `blendMode` (`multiply`, …).
    pub blend: Option<String>,
    /// Filters: the XFL element and properties by JSFL name ([`filters::set_property`]).
    pub filters: Vec<(String, Vec<(String, filters::Value)>)>,
    /// An Alpha colour effect, 0–1.
    pub alpha: Option<f64>,
}

/// The clip instances in `e` (in groups too) given their symbols' names, blend modes and
/// filters.
fn place_clips(e: &mut PageElement, placed: &HashMap<String, (String, &VectorClip)>) {
    match e {
        PageElement::SymbolInstance(i) => {
            if let Some((name, clip)) = i.library_item_name.as_ref().and_then(|n| placed.get(n)) {
                i.library_item_name = Some(name.clone());
                i.blend_mode = clip.blend.clone();
                if let Some(a) = clip.alpha {
                    i.color = color_effect::Effect::Alpha(a * 100.0)
                        .color()
                        .map(|c| ide_model::node::Wrapped::new("color", c));
                }
                if !clip.filters.is_empty() {
                    let mut list = ide_model::List::new("filters");
                    for (kind, props) in &clip.filters {
                        let mut f = filters::new_filter(kind);
                        for (k, v) in props {
                            let _ = filters::set_property(&mut f, k, v);
                        }
                        list.items.push(ide_model::Item::Typed(f));
                    }
                    i.filters = Some(list);
                }
            }
        }
        PageElement::Group(g) => {
            for m in g.members.iter_mut().flat_map(|l| l.iter_mut()) {
                place_clips(m, placed);
            }
        }
        _ => {}
    }
}

/// Renames the bitmaps `e` refers to (instances, bitmap fills; in groups too) by `names`;
/// false when it uses one that has no name (left out).
fn rename_bitmaps(e: &mut PageElement, names: &HashMap<String, Option<String>>) -> bool {
    let to = |n: &mut Option<String>| -> bool {
        match n.as_ref().and_then(|k| names.get(k)) {
            Some(Some(real)) => {
                *n = Some(real.clone());
                true
            }
            Some(None) => false,
            None => true,
        }
    };
    match e {
        PageElement::BitmapInstance(b) => to(&mut b.library_item_name),
        PageElement::Shape(s) => {
            let mut ok = true;
            if let Some(fills) = s.fills.as_mut() {
                for f in fills.iter_mut() {
                    if let Some(ide_model::style::Fill::Bitmap(b)) = f.fill.as_mut() {
                        ok &= to(&mut b.bitmap_path);
                    }
                }
            }
            ok
        }
        PageElement::Group(g) => {
            if let Some(m) = g.members.as_mut() {
                m.items.retain_mut(|it| match it {
                    ide_model::Item::Typed(x) => rename_bitmaps(x, names),
                    _ => true,
                });
            }
            true
        }
        _ => true,
    }
}

/// Modify ▸ Arrange ▸ Lock: the elements at `paths` can't be selected until unlocked
/// (`locked="true"`; a group's members too). Raw shapes can't be locked.
pub fn lock(doc: &Document, paths: &[ElementPath]) -> Result<Command, Error> {
    let cmds: Vec<Command> = paths
        .iter()
        .filter_map(|p| {
            let e = element(doc, p)?;
            let raw = matches!(e, PageElement::Shape(s) if s.is_drawing_object != Some(true));
            if raw || e.is_locked() {
                return None;
            }
            let mut e = e.clone();
            e.set_locked(Some(true));
            Some(Command::Replace {
                path: p.clone(),
                element: Box::new(e),
            })
        })
        .collect();
    if cmds.is_empty() {
        return Err(Error::NoElement);
    }
    Ok(Command::Batch(cmds))
}

/// Modify ▸ Arrange ▸ Unlock All: every locked element shown at `frame` of `timeline`
/// unlocked. Returns the command and the unlocked elements' paths.
pub fn unlock_all(
    doc: &Document,
    timeline: &TimelineRef,
    frame: u32,
) -> Result<(Command, Vec<ElementPath>), Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut cmds = Vec::new();
    let mut paths = Vec::new();
    for (li, layer) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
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
        for (ei, it) in f.elements.iter().flat_map(|l| l.items.iter()).enumerate() {
            let ide_model::Item::Typed(e) = it else {
                continue;
            };
            if !e.is_locked() {
                continue;
            }
            let mut e = e.clone();
            e.set_locked(None);
            let path = ElementPath {
                timeline: timeline.clone(),
                layer: li,
                keyframe: ki,
                element: vec![ei],
            };
            cmds.push(Command::Replace {
                path: path.clone(),
                element: Box::new(e),
            });
            paths.push(path);
        }
    }
    if cmds.is_empty() {
        return Err(Error::NoElement);
    }
    Ok((Command::Batch(cmds), paths))
}

/// [`unlock_all`] inside the group `frame` names (group-editing mode): its locked members.
pub fn unlock_members(
    doc: &Document,
    frame: &FramePath,
) -> Result<(Command, Vec<ElementPath>), Error> {
    let list = list_ref(doc, frame).flatten().ok_or(Error::NoElement)?;
    let (cmds, paths): (Vec<_>, Vec<_>) = (list.items.iter().enumerate())
        .filter_map(|(i, it)| match it {
            ide_model::Item::Typed(e) if e.is_locked() => {
                let mut e = e.clone();
                e.set_locked(None);
                let path = ElementPath {
                    timeline: frame.timeline.clone(),
                    layer: frame.layer,
                    keyframe: frame.keyframe,
                    element: [&frame.group[..], &[i]].concat(),
                };
                let cmd = Command::Replace {
                    path: path.clone(),
                    element: Box::new(e),
                };
                Some((cmd, path))
            }
            _ => None,
        })
        .unzip();
    if cmds.is_empty() {
        return Err(Error::NoElement);
    }
    Ok((Command::Batch(cmds), paths))
}

/// File ▸ Import of a PNG, JPEG, GIF or BMP `bytes` (from `source`, a file path or name; `now`:
/// Unix seconds): a `DOMBitmapItem` and its `bin/*.dat` in the library, as legacy 5.5 writes them
/// (PNG: lossless 32-bit, Photo or Lossless by [`png_photo`]; JPEG: the stream as it is; GIF and
/// BMP: see [`image_import`]; an animated GIF: a bitmap per frame, see `import_animated_gif`). With
/// `to_stage`, also a `DOMBitmapInstance` of it at the top left of that keyframe, on top. One step.
pub fn import_bitmap(
    doc: &Document,
    source: &str,
    bytes: &[u8],
    now: u64,
    to_stage: Option<&FramePath>,
) -> Result<(Command, String), ImportError> {
    let file = source
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source)
        .to_owned();
    if bytes.starts_with(b"GIF8") {
        let frames = image_import::gif(bytes).map_err(ImportError::Decode)?;
        if frames.len() > 1 {
            return import_animated_gif(doc, source, &file, bytes, &frames, now, to_stage);
        }
    }
    let (dat, w, h, kind) = decode_bitmap(bytes)?;
    let jpeg = kind == Stored::Jpeg;
    let photo = kind == Stored::Photo;
    let mut media = doc
        .dom
        .media
        .clone()
        .unwrap_or_else(|| ide_model::List::new("media"));
    let name = free_media_name(&media, &file);
    let href = next_data_href(&media, now);
    let item = ide_model::LibItem {
        kind: "DOMBitmapItem".into(),
        name: Some(name.clone()),
        item_id: Some(format!("{now:08x}-{:08x}", media.iter().count() + 1)),
        source_external_filepath: Some(source.to_owned()),
        source_last_imported: Some(now),
        // Not for a TIFF.
        external_file_crc32: (!is_tiff(bytes)).then(|| u64::from(ide_xfl::zip::crc32(bytes))),
        external_file_size: Some(bytes.len() as u64),
        // A BMP: Photo (no compression type), the import lossless.
        use_imported_jpeg_data: (!jpeg && !photo).then_some(false),
        compression_type: (!jpeg && !photo).then(|| "lossless".into()),
        original_compression_type: (!jpeg).then(|| "lossless".into()),
        quality: Some(50),
        href: Some(name.clone()),
        bitmap_data_href: Some(href.clone()),
        frame_right: Some(f64::from(w) * 20.0),
        frame_bottom: Some(f64::from(h) * 20.0),
        is_jpeg: jpeg.then_some(true),
        ..Default::default()
    };
    media.push(item);
    let mut cmds = vec![Command::SetLibrary {
        media: Some(media),
        files: vec![(format!("bin/{href}"), Some(dat.into()))],
    }];
    if let Some(frame) = to_stage {
        let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
        let mut list = f
            .elements
            .clone()
            .unwrap_or_else(|| ide_model::List::new("elements"));
        list.items
            .push(ide_model::Item::Typed(PageElement::BitmapInstance(
                ide_model::element::BitmapInstance {
                    library_item_name: Some(name.clone()),
                    ..Default::default()
                },
            )));
        cmds.push(Command::SetElements {
            frame: frame.clone(),
            elements: Some(list),
        });
    }
    Ok((Command::Batch(cmds), name))
}

/// File ▸ Import to Library of a PNG as legacy 5.5's menu command does it: the bitmap
/// ([`import_bitmap`]) and a graphic symbol `Symbol <n>` holding an instance of it at its top left.
/// (JSFL's `importFile` makes the bitmap only.)
/// One step; returns the bitmap's name.
pub fn import_png_to_library(
    doc: &Document,
    source: &str,
    bytes: &[u8],
    now: u64,
) -> Result<(Command, String), ImportError> {
    let (c, name) = import_bitmap(doc, source, bytes, now, None)?;
    let mut work = doc.clone();
    apply(&mut work, &c)?;
    let sym = symbol::next_name(&work);
    let id = symbol::item_id(&work, now);
    let mut elements = ide_model::List::new("elements");
    elements
        .items
        .push(ide_model::Item::Typed(PageElement::BitmapInstance(
            ide_model::element::BitmapInstance {
                library_item_name: Some(name.clone()),
                ..Default::default()
            },
        )));
    let file = symbol::symbol_file(&sym, symbol::Kind::Graphic, &id, now, elements);
    let s = symbol::add_symbol(&work, &sym, symbol::Kind::Graphic, id, now, file);
    Ok((Command::Batch(vec![c, s]), name))
}

/// File ▸ Import to Stage of a numbered sequence (`files`: path and bytes, in order), as legacy 5.5
/// imports it when asked "import all of the images in the sequence?": image `k` goes onto frame
/// `first + k` of `layer`, made a keyframe ([`frames::blank_keyframe_at`]), at the top left, each
/// its own bitmap item. One step.
/// Returns the items' names.
pub fn import_sequence(
    doc: &Document,
    files: &[(String, Vec<u8>)],
    now: u64,
    timeline: &TimelineRef,
    layer: usize,
    first: u32,
) -> Result<(Command, Vec<String>), ImportError> {
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    let mut names = Vec::new();
    for (k, (source, bytes)) in files.iter().enumerate() {
        let f = first + k as u32;
        let c = frames::blank_keyframe_at(&work, timeline, layer, f)?;
        apply(&mut work, &c)?;
        cmds.push(c);
        let keyframe = frames::keyframe_index(&work, timeline, layer, f).ok_or(Error::NoElement)?;
        let fp = FramePath {
            timeline: timeline.clone(),
            layer,
            keyframe,
            group: Vec::new(),
        };
        let (c, name) = import_bitmap(&work, source, bytes, now, Some(&fp))?;
        apply(&mut work, &c)?;
        cmds.push(c);
        names.push(name);
    }
    Ok((Command::Batch(cmds), names))
}

/// The files of the numbered sequence `path` starts (legacy 5.5's "This file appears to be part of
/// a sequence of images"): its name ends in a number (`s0001.png`, `m1.png`) and the next number's
/// file is there (`exists`); then `path` and each following number's file up to the first missing
/// one. Padded numbers keep their width. `None` when it isn't a sequence (no number, or no next
/// file).
pub fn numbered_sequence(path: &str, exists: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    let cut = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let (dir, file) = path.split_at(cut);
    let dot = file.rfind('.').unwrap_or(file.len());
    let (stem, ext) = file.split_at(dot);
    let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let (prefix, num) = stem.split_at(stem.len() - digits);
    let width = if num.starts_with('0') { digits } else { 0 };
    let mut n: u64 = num.parse().ok()?;
    let name = |n: u64| format!("{dir}{prefix}{n:0width$}{ext}");
    let mut out = vec![path.to_owned()];
    loop {
        n += 1;
        let next = name(n);
        if !exists(&next) {
            break;
        }
        out.push(next);
    }
    (out.len() > 1).then_some(out)
}

/// Keyframes put on keyframe `fp`'s layer from that keyframe's frame on, as File ▸ Import puts an
/// animated GIF's or a SWF's frames: the keyframe and what follows it make way, the frames after
/// moved along. `keyframes(start)` makes them from frame `start` and says how many frames they
/// take.
pub(crate) fn insert_keyframes(
    doc: &Document,
    fp: &FramePath,
    keyframes: impl Fn(u32) -> (Vec<ide_model::Frame>, u32),
) -> Result<Command, Error> {
    let tl = doc.timeline(&fp.timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoTimeline)?;
    let layer = layers.iter_mut().nth(fp.layer).ok_or(Error::NoTimeline)?;
    let old = layer
        .frames
        .clone()
        .unwrap_or_else(|| ide_model::List::new("frames"));
    let start = old
        .iter()
        .nth(fp.keyframe)
        .and_then(|f| f.index)
        .unwrap_or(0);
    let (ours, len) = keyframes(start);
    let mut list = ide_model::List::new("frames");
    for f in old.iter() {
        let i = f.index.unwrap_or(0);
        let mut f = f.clone();
        if i < start {
            // Cut where the imported frames start.
            let end = (i + f.duration()).min(start);
            f.duration = (end - i > 1).then_some(end - i);
            list.items.push(ide_model::Item::Typed(f));
        } else if i > start {
            f.index = Some(i + len);
            list.items.push(ide_model::Item::Typed(f));
        }
    }
    let at = list
        .items
        .iter()
        .position(|it| matches!(it, ide_model::Item::Typed(f) if f.index.unwrap_or(0) > start))
        .unwrap_or(list.items.len());
    for (k, f) in ours.into_iter().enumerate() {
        list.items.insert(at + k, ide_model::Item::Typed(f));
    }
    layer.frames = Some(list);
    Ok(Command::SetLayers {
        timeline: fp.timeline.clone(),
        layers: Some(layers),
    })
}

/// An animated GIF imported (`agif_*`): a lossless bitmap per frame (the first named after the
/// file, the others `Bitmap <n>`), each shown for its delay times the frame rate, rounded up. To
/// the stage: keyframes on the frame's layer from its keyframe on, the frames after moved along.
/// Else a new movie clip holding them. Legacy 5.5 also keeps the file itself as `LIBRARY/<first>`
/// and `LIBRARY/<last>`, and gives only the first item the file's path, and the first and last its
/// size and CRC.
fn import_animated_gif(
    doc: &Document,
    source: &str,
    file: &str,
    bytes: &[u8],
    frames: &[(image_import::Picture, u16)],
    now: u64,
    to_stage: Option<&FramePath>,
) -> Result<(Command, String), ImportError> {
    let mut media = doc
        .dom
        .media
        .clone()
        .unwrap_or_else(|| ide_model::List::new("media"));
    let mut files = Vec::new();
    let mut names = Vec::new();
    let last = frames.len() - 1;
    let taken = |media: &ide_model::List<ide_model::LibItem>, n: &str| {
        media.iter().any(|m| m.name.as_deref() == Some(n)) || symbol::name_taken(doc, n)
    };
    for (k, (pic, _)) in frames.iter().enumerate() {
        let (w, h) = pic.size();
        if w > 2880 || h > 2880 {
            return Err(ImportError::TooLarge(w, h));
        }
        let name = if k == 0 {
            free_media_name(&media, file)
        } else {
            (k + 1..)
                .map(|n| format!("Bitmap {n}"))
                .find(|n| !taken(&media, n))
                .unwrap_or_default()
        };
        let href = next_data_href(&media, now);
        let crc = (k == 0 || k == last).then(|| u64::from(ide_xfl::zip::crc32(bytes)));
        media.push(ide_model::LibItem {
            kind: "DOMBitmapItem".into(),
            name: Some(name.clone()),
            item_id: Some(format!("{now:08x}-{:08x}", media.iter().count() + 1)),
            source_external_filepath: (k == 0).then(|| source.to_owned()),
            source_last_imported: Some(now),
            external_file_crc32: crc,
            external_file_size: crc.map(|_| bytes.len() as u64),
            use_imported_jpeg_data: Some(false),
            compression_type: Some("lossless".into()),
            original_compression_type: Some("lossless".into()),
            quality: Some(50),
            href: Some(name.clone()),
            bitmap_data_href: Some(href.clone()),
            frame_right: Some(f64::from(w) * 20.0),
            frame_bottom: Some(f64::from(h) * 20.0),
            ..Default::default()
        });
        files.push((format!("bin/{href}"), Some(pic.dat().into())));
        if k == 0 || k == last {
            files.push((format!("LIBRARY/{name}"), Some(bytes.to_vec().into())));
        }
        names.push(name);
    }
    // The keyframes, from frame `start`.
    let fps = doc.dom.frame_rate();
    let keyframes = |start: u32| -> (Vec<ide_model::Frame>, u32) {
        let mut at = start;
        let mut out = Vec::new();
        for ((_, delay), name) in frames.iter().zip(&names) {
            let n = ((f64::from(*delay) * fps / 100.0) - 1e-9).ceil().max(1.0) as u32;
            let mut list = ide_model::List::new("elements");
            list.items
                .push(ide_model::Item::Typed(PageElement::BitmapInstance(
                    ide_model::element::BitmapInstance {
                        library_item_name: Some(name.clone()),
                        ..Default::default()
                    },
                )));
            out.push(ide_model::Frame {
                index: Some(at),
                duration: (n > 1).then_some(n),
                key_mode: Some(9728),
                elements: Some(list),
                ..Default::default()
            });
            at += n;
        }
        (out, at - start)
    };
    let next_id = format!("{now:08x}-{:08x}", media.iter().count() + 1);
    let mut cmds = vec![Command::SetLibrary {
        media: Some(media),
        files,
    }];
    match to_stage {
        Some(fp) => cmds.push(insert_keyframes(doc, fp, keyframes)?),
        None => {
            let sym = symbol::next_name(doc);
            let id = next_id;
            let mut f = symbol::symbol_file(
                &sym,
                symbol::Kind::MovieClip,
                &id,
                now,
                ide_model::List::new("elements"),
            );
            if let Some(layer) = f
                .item
                .timeline
                .as_mut()
                .and_then(|l| l.iter_mut().next())
                .and_then(|t| t.layers.as_mut())
                .and_then(|l| l.iter_mut().next())
            {
                let mut list = ide_model::List::new("frames");
                list.items
                    .extend(keyframes(0).0.into_iter().map(ide_model::Item::Typed));
                layer.frames = Some(list);
            }
            cmds.push(symbol::add_symbol(
                doc,
                &sym,
                symbol::Kind::MovieClip,
                id,
                now,
                f,
            ));
        }
    }
    Ok((Command::Batch(cmds), names[0].clone()))
}

/// `library.updateItem` on a bitmap: its source file read again. The item keeps its name and
/// settings; its data (a new `bitmapDataHRef`), size and import time are the new file's, and
/// instances show the new picture at their own place (so a larger one is larger on the stage).
pub fn replace_bitmap(
    doc: &Document,
    name: &str,
    bytes: &[u8],
    now: u64,
) -> Result<Command, ImportError> {
    let (dat, w, h, kind) = decode_bitmap(bytes)?;
    let jpeg = kind == Stored::Jpeg;
    let mut media = doc.dom.media.clone().ok_or(Error::NoSymbol)?;
    let others = {
        let mut m = media.clone();
        m.items
            .retain(|i| !matches!(i, ide_model::Item::Typed(t) if t.name.as_deref() == Some(name)));
        m
    };
    let href = next_data_href(&others, now);
    let it = media
        .iter_mut()
        .find(|m| m.kind == "DOMBitmapItem" && m.name.as_deref() == Some(name))
        .ok_or(Error::NoSymbol)?;
    let old = it.bitmap_data_href.replace(href.clone());
    it.source_last_imported = Some(now);
    it.external_file_crc32 = (!is_tiff(bytes)).then(|| u64::from(ide_xfl::zip::crc32(bytes)));
    it.external_file_size = Some(bytes.len() as u64);
    it.frame_left = None;
    it.frame_top = None;
    it.frame_right = Some(f64::from(w) * 20.0);
    it.frame_bottom = Some(f64::from(h) * 20.0);
    it.is_jpeg = jpeg.then_some(true);
    if jpeg {
        it.use_imported_jpeg_data = None;
        it.original_compression_type = None;
    } else {
        it.use_imported_jpeg_data = Some(false);
        it.compression_type = Some("lossless".into());
        it.original_compression_type = Some("lossless".into());
    }
    let mut files = vec![(format!("bin/{href}"), Some(dat.into()))];
    if let Some(o) = old.filter(|o| *o != href) {
        files.push((format!("bin/{o}"), None));
    }
    Ok(Command::SetLibrary {
        media: Some(media),
        files,
    })
}

/// `bitmapInstance.setBits`: library bitmap `name` takes the given pixels (premultiplied `A R G B`,
/// `width * height` of them), stored as they are. It keeps its name, source and settings; its data
/// (a new `bitmapDataHRef`) and size are new, so every instance shows them.
pub fn set_bitmap_pixels(
    doc: &Document,
    name: &str,
    width: u16,
    height: u16,
    argb: &[u8],
    now: u64,
) -> Result<Command, Error> {
    let mut media = doc.dom.media.clone().ok_or(Error::NoSymbol)?;
    let others = {
        let mut m = media.clone();
        m.items
            .retain(|i| !matches!(i, ide_model::Item::Typed(t) if t.name.as_deref() == Some(name)));
        m
    };
    let href = next_data_href(&others, now);
    let it = media
        .iter_mut()
        .find(|m| m.kind == "DOMBitmapItem" && m.name.as_deref() == Some(name))
        .ok_or(Error::NoSymbol)?;
    let old = it.bitmap_data_href.replace(href.clone());
    it.frame_left = None;
    it.frame_top = None;
    it.frame_right = Some(f64::from(width) * 20.0);
    it.frame_bottom = Some(f64::from(height) * 20.0);
    it.is_jpeg = None;
    let dat = ide_xfl::bitmap::encode_lossless_argb(width, height, argb);
    let mut files = vec![(format!("bin/{href}"), Some(dat.into()))];
    if let Some(o) = old.filter(|o| *o != href) {
        files.push((format!("bin/{o}"), None));
    }
    Ok(Command::SetLibrary {
        media: Some(media),
        files,
    })
}

/// A PNG or JPEG as the library keeps it: the `bin/` data, its size, and whether it's a
/// JPEG.
/// A PNG's size and its pixels as 8-bit RGBA.
pub fn png_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => px
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("palette left unexpanded".into()),
    };
    Ok((info.width, info.height, rgba))
}

/// Whether a file is a TIFF (by its header).
fn is_tiff(bytes: &[u8]) -> bool {
    bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*")
}

/// How an imported picture is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stored {
    Jpeg,
    /// PNG, GIF, TIFF: lossless.
    Lossless,
    /// BMP, and a PNG that would be much smaller as a JPEG ([`png_photo`]): lossless
    /// data, Photo compression.
    Photo,
}

/// How much bigger than its JPEG a PNG's lossless data may be before legacy 5.5 imports it as
/// Photo: between 851 (still Lossless) and 863 (Photo).
const PNG_PHOTO_MARGIN: usize = 857;

/// Whether legacy 5.5 imports a PNG of these straight RGBA pixels as Photo (105 PNGs): when its
/// lossless data (32-bit premultiplied ARGB, zlib level 9, as published) is more than
/// [`PNG_PHOTO_MARGIN`] bytes bigger than its JPEG at quality 80. Neither the colour count nor the
/// PNG's own size decides it: smooth images of 400 colours and small noisy ones of 256 stay
/// Lossless, noise of 140 colours at 32 × 32 doesn't. Only PNG: BMP is always Photo, GIF and TIFF
/// Lossless.
pub(crate) fn png_photo(w: usize, h: usize, rgba: &[u8]) -> bool {
    let mut argb = Vec::with_capacity(rgba.len());
    let mut rgb = Vec::with_capacity(w * h * 3);
    for p in rgba.as_chunks::<4>().0 {
        let a = u32::from(p[3]);
        let m = |c: u8| (u32::from(c) * a / 255) as u8;
        argb.extend([p[3], m(p[0]), m(p[1]), m(p[2])]);
        rgb.extend(&p[..3]);
    }
    let lossless = ide_deflate::zlib_compress(&argb, 9).len();
    let jpeg = ide_jpeg::encode(&rgb, w, h, 80, false).len();
    lossless > jpeg + PNG_PHOTO_MARGIN
}

/// A palette PNG, or an 8-bit grey one without transparency, as legacy 5.5 stores it: 8 bits a
/// pixel with a palette: the PNG's own palette (its `tRNS` alphas) and indices, whatever their
/// depth; for grey a ramp of 256, the grey being the index. `None` for other PNGs (32 bits).
fn png_palette(bytes: &[u8], w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let (mut plte, mut trns): (&[u8], &[u8]) = (&[], &[]);
    let (mut depth, mut color) = (0u8, 0u8);
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().ok()?) as usize;
        let data = bytes.get(at + 8..at + 8 + len)?;
        match &bytes[at + 4..at + 8] {
            b"IHDR" if len >= 10 => (depth, color) = (data[8], data[9]),
            b"PLTE" => plte = data,
            b"tRNS" => trns = data,
            b"IDAT" | b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    let n = (w * h) as usize;
    if rgba.len() != n * 4 {
        return None;
    }
    let (palette, indices): (Vec<[u8; 4]>, Vec<u8>) = match color {
        3 => {
            let pal: Vec<[u8; 4]> = plte
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let a = trns.get(i).copied().unwrap_or(255);
                    let m = |v: u8| (u32::from(v) * u32::from(a) / 255) as u8;
                    [a, m(c[0]), m(c[1]), m(c[2])]
                })
                .collect();
            let raw: Vec<[u8; 4]> = plte
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
                .map(|(i, c)| [c[0], c[1], c[2], trns.get(i).copied().unwrap_or(255)])
                .collect();
            let mut idx = Vec::with_capacity(n);
            for p in rgba.as_chunks::<4>().0 {
                let i = raw.iter().position(|c| c == p).or_else(|| {
                    // Fully transparent pixels may decode to any colour.
                    (p[3] == 0)
                        .then(|| raw.iter().position(|c| c[3] == 0))
                        .flatten()
                })?;
                idx.push(i as u8);
            }
            (pal, idx)
        }
        0 if depth == 8 && trns.is_empty() => (
            (0..=255u8).map(|v| [255, v, v, v]).collect(),
            rgba.as_chunks::<4>().0.iter().map(|p| p[0]).collect(),
        ),
        _ => return None,
    };
    let alpha = palette.iter().any(|c| c[0] < 255);
    Some(ide_xfl::bitmap::encode_palette(
        w as u16, h as u16, 8, &palette, &indices, alpha,
    ))
}

pub(crate) fn decode_bitmap(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32, Stored), ImportError> {
    let jpeg = bytes.starts_with(&[0xFF, 0xD8]);
    let mut kind = if jpeg { Stored::Jpeg } else { Stored::Lossless };
    let (dat, w, h) = if jpeg {
        let (w, h) = ide_xfl::bitmap::size(bytes).ok_or(ImportError::Format)?;
        // Legacy 5.5 keeps the JPEG as it is and appends its frame rectangle (left, right, top,
        // bottom in twips, u32 little-endian), which it reads the size from.
        let mut dat = bytes.to_vec();
        for v in [0, w * 20, 0, h * 20] {
            dat.extend_from_slice(&v.to_le_bytes());
        }
        (dat, w, h)
    } else if bytes.starts_with(b"\x89PNG") {
        let (w, h, rgba) = png_rgba(bytes).map_err(ImportError::Decode)?;
        if w > 2880 || h > 2880 {
            return Err(ImportError::TooLarge(w, h));
        }
        if png_photo(w as usize, h as usize, &rgba) {
            kind = Stored::Photo;
        }
        let dat = png_palette(bytes, w, h, &rgba)
            .unwrap_or_else(|| ide_xfl::bitmap::encode_lossless(w as u16, h as u16, &rgba));
        (dat, w, h)
    } else if bytes.starts_with(b"GIF8") || bytes.starts_with(b"BM") || is_tiff(bytes) {
        let pic = if is_tiff(bytes) {
            // TIFF: lossless, like a PNG.
            image_import::tiff(bytes).map_err(ImportError::Decode)?
        } else if bytes.starts_with(b"BM") {
            kind = Stored::Photo;
            image_import::bmp(bytes).map_err(ImportError::Decode)?
        } else {
            // An animated GIF's first frame (`import_gif` makes the others).
            image_import::gif(bytes)
                .map_err(ImportError::Decode)?
                .swap_remove(0)
                .0
        };
        let (w, h) = pic.size();
        if w > 2880 || h > 2880 {
            return Err(ImportError::TooLarge(w, h));
        }
        (pic.dat(), w, h)
    } else {
        return Err(ImportError::Format);
    };
    if w > 2880 || h > 2880 {
        return Err(ImportError::TooLarge(w, h));
    }
    Ok((dat, w, h, kind))
}

/// A library name for an imported `file` not yet in `media` (legacy 5.5 asks; we number: `a 2.png`,
/// `a 3.png`, …).
pub(crate) fn free_media_name(media: &ide_model::List<ide_model::LibItem>, file: &str) -> String {
    let taken = |n: &str| media.iter().any(|m| m.name.as_deref() == Some(n));
    let mut name = file.to_owned();
    let mut k = 2;
    while taken(&name) {
        name = match file.rsplit_once('.') {
            Some((stem, ext)) => format!("{stem} {k}.{ext}"),
            None => format!("{file} {k}"),
        };
        k += 1;
    }
    name
}

/// A new media data file's name, `M <n> <time>.dat`, n one past the highest bitmap or sound or
/// video file in use (legacy 5.5 numbers them in one series).
pub(crate) fn next_data_href(media: &ide_model::List<ide_model::LibItem>, now: u64) -> String {
    let n = media
        .iter()
        .filter_map(|m| {
            m.bitmap_data_href
                .as_deref()
                .or(m.sound_data_href.as_deref())
                .or(m.video_data_href.as_deref())
        })
        .filter_map(|h| h.strip_prefix("M ")?.split(' ').next()?.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    format!("M {n} {now}.dat")
}

/// A bitmap fill of the library bitmap `name` (clipped, as legacy 5.5's Color panel makes it),
/// sized from the library; `None` if there is no such bitmap.
pub fn bitmap_paint(doc: &Document, name: &str) -> Option<ide_geom::xfl::BitmapPaint> {
    let item = doc
        .dom
        .media
        .as_ref()?
        .iter()
        .find(|m| m.kind == "DOMBitmapItem" && m.name.as_deref() == Some(name))?;
    Some(ide_geom::xfl::BitmapPaint {
        path: name.to_owned(),
        width: item.frame_right.unwrap_or(0.0) / 20.0,
        height: item.frame_bottom.unwrap_or(0.0) / 20.0,
        clipped: true,
    })
}

/// The matrix of shape element `path` (not inside a group) and the shape.
fn shape_and_matrix<'a>(
    doc: &'a Document,
    path: &ElementPath,
) -> Option<(&'a ide_model::Shape, [f64; 6])> {
    if path.element.len() != 1 {
        return None;
    }
    let e = element(doc, path)?;
    let PageElement::Shape(shape) = e else {
        return None;
    };
    Some((
        shape,
        element_matrix(e).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
    ))
}

/// Gradient Transform: the gradient or bitmap fill under stage point `p` (pixels) in the
/// shape at `path` (a frame's merge shape or a drawing object, not inside a group): its
/// style index and its frame on the stage.
pub fn fill_frame_at(
    doc: &Document,
    path: &ElementPath,
    p: (f64, f64),
) -> Option<(u32, ide_geom::xfl::FillFrame)> {
    let (shape, em) = shape_and_matrix(doc, path)?;
    // The point in the shape's own coordinates.
    let det = em[0] * em[3] - em[1] * em[2];
    if det.abs() < 1e-12 {
        return None;
    }
    let (x, y) = (p.0 - em[4], p.1 - em[5]);
    let local = ((em[3] * x - em[2] * y) / det, (em[0] * y - em[1] * x) / det);
    let map = ide_geom::xfl::from_shape(shape);
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let index = ide_geom::ops::fill_at(&map, &map.faces(), (local.0 * k, local.1 * k));
    Some((index, fill_frame(doc, path, index)?))
}

/// Gradient Transform: the frame on the stage of fill style `index` of the shape at
/// `path`, if it is a gradient or bitmap fill.
pub fn fill_frame(
    doc: &Document,
    path: &ElementPath,
    index: u32,
) -> Option<ide_geom::xfl::FillFrame> {
    let (shape, em) = shape_and_matrix(doc, path)?;
    let fill = shape
        .fills
        .as_ref()?
        .iter()
        .find(|f| f.index == Some(index))?
        .fill
        .as_ref()?;
    let size = match fill {
        ide_model::style::Fill::Bitmap(b) => {
            let bp = bitmap_paint(doc, b.bitmap_path.as_deref()?)?;
            Some((bp.width, bp.height))
        }
        _ => None,
    };
    Some(ide_geom::xfl::FillFrame::of(fill, size)?.transformed(em))
}

/// Gradient Transform: sets fill style `index` of the shape at `path` to `frame` (on the
/// stage, as [`fill_frame_at`] gives it). One step; undo puts the shape back exactly.
pub fn set_fill_frame(
    doc: &Document,
    path: &ElementPath,
    index: u32,
    frame: ide_geom::xfl::FillFrame,
) -> Result<Command, Error> {
    let Some(PageElement::Shape(shape)) = element(doc, path) else {
        return Err(Error::Unsupported);
    };
    let mut shape = shape.clone();
    let em = element_matrix(&PageElement::Shape(shape.clone()))
        .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let det = em[0] * em[3] - em[1] * em[2];
    if det.abs() < 1e-12 {
        return Err(Error::Unsupported);
    }
    // Back into the shape's own coordinates.
    let inv = [
        em[3] / det,
        -em[1] / det,
        -em[2] / det,
        em[0] / det,
        (em[2] * em[5] - em[3] * em[4]) / det,
        (em[1] * em[4] - em[0] * em[5]) / det,
    ];
    let m = frame.transformed(inv).matrix();
    let style = shape
        .fills
        .as_mut()
        .and_then(|l| l.iter_mut().find(|f| f.index == Some(index)))
        .ok_or(Error::NoElement)?;
    let slot = match style.fill.as_mut() {
        Some(ide_model::style::Fill::Gradient(g)) => {
            if g.kind == "RadialGradient" && g.focal_point_ratio.unwrap_or(0.0) != frame.focal {
                // Written as legacy 5.5 writes it: 15 significant digits (68/255 is
                // "0.266666666666667").
                g.focal_point_ratio = (frame.focal != 0.0).then(|| {
                    ide_model::document::format_angle(frame.focal)
                        .parse()
                        .unwrap_or(frame.focal)
                });
            }
            &mut g.matrix
        }
        Some(ide_model::style::Fill::Bitmap(b)) => &mut b.matrix,
        _ => return Err(Error::Unsupported),
    };
    let opt = |v: f64, default: f64| (v != default).then_some(v);
    *slot = Some(Wrapped::new(
        "matrix",
        Matrix {
            a: opt(m[0], 1.0),
            b: opt(m[1], 0.0),
            c: opt(m[2], 0.0),
            d: opt(m[3], 1.0),
            tx: opt(m[4], 0.0),
            ty: opt(m[5], 0.0),
            ..Default::default()
        },
    ));
    Ok(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Shape(shape)),
    })
}

/// Subselection: the map of the shape at `path` (a frame's merge shape, in frame
/// coordinates; or a drawing object, in its own) and the matrix from those coordinates to
/// the frame's (pixels).
pub fn shape_map(doc: &Document, path: &ElementPath) -> Option<(ide_geom::Map, [f64; 6])> {
    const ID: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    if is_merge_shape(doc, path) {
        let frame = path.frame();
        return merge_map(doc, &frame).map(|m| (m, ID));
    }
    let (shape, em) = shape_and_matrix(doc, path)?;
    Some((ide_geom::xfl::from_shape(shape), em))
}

/// Subselection: the shape at `path` reshaped by `f` (given its map as [`shape_map`]
/// gives it), as one step.
pub fn reshape_shape(
    doc: &Document,
    path: &ElementPath,
    f: impl FnOnce(&ide_geom::Map) -> ide_geom::Map,
) -> Result<Command, Error> {
    if is_merge_shape(doc, path) {
        let frame = path.frame();
        return edit_merge(doc, &frame, |m, _| Some(f(m)))?.ok_or(Error::NoElement);
    }
    let Some(PageElement::Shape(s)) = element(doc, path) else {
        return Err(Error::Unsupported);
    };
    let mut shape = s.clone();
    let m = f(&ide_geom::xfl::from_shape(&shape));
    ide_geom::xfl::store(&mut shape, &m);
    Ok(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Shape(shape)),
    })
}

/// The cubic source records of the shape at `path` (merge shape or drawing object): the
/// Subselection tool edits the paths they describe as cubics (`ide_geom::cubic`).
pub fn shape_cubics(doc: &Document, path: &ElementPath) -> Vec<ide_xfl::cubics::Record> {
    let shape = if is_merge_shape(doc, path) {
        let frame = path.frame();
        merge_state(doc, &frame).ok().map(|(_, _, s, _)| s)
    } else {
        match element(doc, path) {
            Some(PageElement::Shape(s)) => Some(s.clone()),
            _ => None,
        }
    };
    shape
        .and_then(|s| s.edges)
        .map(|l| {
            l.iter()
                .filter_map(|e| e.cubics.as_deref())
                .filter_map(|c| ide_xfl::cubics::parse(c).ok())
                .flatten()
                .collect()
        })
        .unwrap_or_default()
}

/// As [`reshape_shape`], `f` also giving cubic source records for what it reshaped (kept
/// where their pieces are edges of the result).
pub fn reshape_shape_with(
    doc: &Document,
    path: &ElementPath,
    f: impl FnOnce(&ide_geom::Map) -> (ide_geom::Map, Vec<ide_xfl::cubics::Record>),
) -> Result<Command, Error> {
    if is_merge_shape(doc, path) {
        let frame = path.frame();
        return edit_merge(doc, &frame, |m, shape| {
            let (out, recs) = f(m);
            add_cubics(shape, &recs);
            Some(out)
        })?
        .ok_or(Error::NoElement);
    }
    let Some(PageElement::Shape(s)) = element(doc, path) else {
        return Err(Error::Unsupported);
    };
    let mut shape = s.clone();
    let (m, recs) = f(&ide_geom::xfl::from_shape(&shape));
    add_cubics(&mut shape, &recs);
    ide_geom::xfl::store(&mut shape, &m);
    Ok(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Shape(shape)),
    })
}

/// What the Eyedropper picks up.
#[derive(Debug, Clone, PartialEq)]
pub enum Sample {
    /// A fill, with its gradient's or bitmap's matrix on the frame (frame pixels), which Lock Fill
    /// keeps.
    Fill(ide_geom::xfl::Paint, Option<[f64; 6]>),
    Stroke(ide_geom::xfl::Pen),
}

/// A shape's fill style as the toolbar holds a fill.
pub(crate) fn paint_of(
    doc: &Document,
    fill: &ide_model::style::Fill,
) -> Option<ide_geom::xfl::Paint> {
    use ide_geom::xfl::{GradientPaint, Paint, Pattern};
    use ide_model::style::Fill;
    Some(match fill {
        Fill::Solid(c) => Paint {
            alpha: c.alpha.unwrap_or(1.0),
            ..Paint::solid(c.color.as_deref().unwrap_or("#000000"))
        },
        Fill::Gradient(g) => {
            let stops: Vec<(f64, String, f64)> = g
                .entries
                .iter()
                .map(|e| {
                    (
                        e.ratio.unwrap_or(0.0),
                        e.color.clone().unwrap_or_else(|| "#000000".into()),
                        e.alpha.unwrap_or(1.0),
                    )
                })
                .collect();
            let first = stops.first().cloned()?;
            Paint {
                pattern: Some(Pattern::Gradient(GradientPaint {
                    radial: g.kind == "RadialGradient",
                    stops,
                    flow: ide_geom::xfl::Flow::from_spread_method(g.spread_method.as_deref()),
                    linear_rgb: g.interpolation_method.as_deref() == Some("linearRGB"),
                })),
                alpha: first.2,
                ..Paint::solid(&first.1)
            }
        }
        Fill::Bitmap(b) => Paint {
            pattern: Some(Pattern::Bitmap(bitmap_paint(
                doc,
                b.bitmap_path.as_deref()?,
            )?)),
            ..Paint::solid("#000000")
        },
    })
}

/// A stroke as the toolbar holds one: its colour (a gradient stroke's first stop), weight,
/// caps, joins and style.
pub(crate) fn pen_of(doc: &Document, k: &ide_model::style::Stroke) -> Option<ide_geom::xfl::Pen> {
    let paint = paint_of(doc, k.fill.as_ref().and_then(|w| w.get())?)?;
    Some(ide_geom::xfl::Pen {
        paint: ide_geom::xfl::Paint {
            pattern: None,
            ..paint
        },
        weight: k.weight.unwrap_or(1.0),
        caps: k.caps.clone(),
        joints: k.joints.clone(),
        style: ide_geom::xfl::PenStyle::of(k),
        more: ide_geom::xfl::PenMore {
            // No `scaleMode` is Scale None.
            scale: match k.scale_mode.as_deref() {
                Some("normal") => None,
                None => Some("none".into()),
                Some(m) => Some(m.into()),
            },
            hinting: k.pixel_hinting == Some(true),
            miter: k.miter_limit,
            sharp: (k.kind == "SolidStroke" || k.kind.is_empty())
                && k.extra
                    .attrs
                    .iter()
                    .any(|(n, v)| n == "sharpCorners" && v == "true"),
            hairline: k.solid_style.as_deref() == Some("hairline"),
        },
    })
}

/// The Eyedropper at stage point `p` (pixels) on the shape at `path`: the stroke there
/// (within `reach` pixels), else the fill there, as the toolbar would hold it.
pub fn sample_at(doc: &Document, path: &ElementPath, p: (f64, f64), reach: f64) -> Option<Sample> {
    // A primitive as its drawn outline, in its own coordinates (its fill and its whole stroke are
    // picked up).
    let (shape, map, em) = match element(doc, path)? {
        PageElement::Shape(shape) => {
            let (map, em) = shape_map(doc, path)?;
            (shape.clone(), map, em)
        }
        PageElement::Primitive(pr) => {
            let s = ide_geom::primitive::shape(pr);
            let em = element_matrix(&PageElement::Primitive(pr.clone()))
                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            let map = ide_geom::xfl::from_shape(&s);
            (s, map, em)
        }
        _ => return None,
    };
    let det = em[0] * em[3] - em[1] * em[2];
    if det.abs() < 1e-12 {
        return None;
    }
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let (x, y) = (p.0 - em[4], p.1 - em[5]);
    let q = (
        (em[3] * x - em[2] * y) / det * k,
        (em[0] * y - em[1] * x) / det * k,
    );
    // A merge shape's styles are its own even when its map is the frame's.
    if let Some(part) = ide_geom::select::pick(&map, q, reach * k)
        && let Some(&e) = part.strokes.first()
    {
        let id = map.edges[e].stroke;
        let st = shape
            .strokes
            .as_ref()?
            .iter()
            .find(|s| s.index == Some(id))?;
        // The whole stroke: colour, weight, style, caps and joins.
        return Some(Sample::Stroke(pen_of(doc, st.stroke.as_ref()?)?));
    }
    let id = ide_geom::ops::fill_at(&map, &map.faces(), q);
    let fs = shape.fills.as_ref()?.iter().find(|f| f.index == Some(id))?;
    let fill = fs.fill.as_ref()?;
    let own = match fill {
        ide_model::style::Fill::Gradient(g) => Some(g.matrix.as_ref().and_then(|w| w.get())),
        ide_model::style::Fill::Bitmap(b) => Some(b.matrix.as_ref().and_then(|w| w.get())),
        ide_model::style::Fill::Solid(_) => None,
    };
    let at = own.map(|m| {
        let m = m.map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
        compose(em, m)
    });
    Some(Sample::Fill(paint_of(doc, fill)?, at))
}

/// The names of the library's bitmaps, in library order.
pub fn bitmap_names(doc: &Document) -> Vec<String> {
    doc.dom
        .media
        .as_ref()
        .map(|l| {
            l.iter()
                .filter(|m| m.kind == "DOMBitmapItem")
                .filter_map(|m| m.name.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// The edges of `new` with fill 1 on a side: the area a gradient fill is fitted to.
/// The edges of `new` its stroke is drawn along (a gradient stroke is fitted to them).
fn stroked(new: &ide_geom::Map) -> Vec<ide_geom::Seg> {
    new.edges
        .iter()
        .filter(|e| e.stroke != 0)
        .map(|e| e.seg)
        .collect()
}

fn filled(new: &ide_geom::Map) -> Vec<ide_geom::Seg> {
    new.edges
        .iter()
        .filter(|e| e.fill0 == 1 || e.fill1 == 1)
        .map(|e| e.seg)
        .collect()
}

/// Draws `new` onto the frame's merge shape (merge drawing). In `new`, fill 1 means
/// `fill` and stroke 1 means `stroke`; 0 means none.
pub fn draw_on_frame(
    doc: &Document,
    frame: &FramePath,
    new: &ide_geom::Map,
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
) -> Result<Command, Error> {
    draw_on_frame_with(doc, frame, new, fill, stroke, &[])
}

/// The shape's edge list with legacy 5.5's cubic source records (`<Edge cubics>`) added; saving the
/// shape keeps those whose pieces are among its edges (`ide_geom::xfl::store`).
fn add_cubics(shape: &mut ide_model::Shape, cubics: &[ide_xfl::cubics::Record]) {
    if cubics.is_empty() {
        return;
    }
    shape
        .edges
        .get_or_insert_with(|| ide_model::List::new("edges"))
        .push(ide_model::Edge {
            cubics: Some(ide_xfl::cubics::write(cubics)),
            ..Default::default()
        });
}

/// As [`draw_on_frame`], with the cubic source of what is drawn (the Pen's), kept where
/// its pieces survive the merge.
pub fn draw_on_frame_with(
    doc: &Document,
    frame: &FramePath,
    new: &ide_geom::Map,
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
    cubics: &[ide_xfl::cubics::Record],
) -> Result<Command, Error> {
    draw_on_frame_core(doc, frame, new, fill, stroke, cubics, None, true)
}

/// [`draw_on_frame`] or [`draw_object`] (`object`) as a script draws (JSFL `addNewRectangle`,
/// `addNewLine`, …): a gradient or bitmap stroke isn't fitted to what it is drawn along, as in
/// legacy 5.5; the drawing tools' are.
pub fn draw_scripted(
    doc: &Document,
    frame: &FramePath,
    new: &ide_geom::Map,
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
    object: bool,
) -> Result<Command, Error> {
    if object {
        draw_object_core(doc, frame, new, fill, stroke, &[], None, false)
    } else {
        draw_on_frame_core(doc, frame, new, fill, stroke, &[], None, false)
    }
}

/// [`draw_on_frame`] or [`draw_object`] (`object`), a gradient or bitmap fill given Lock
/// Fill's matrix `lock` (frame pixels) rather than fitted: the Brush with Lock Fill on.
pub fn draw_locked(
    doc: &Document,
    frame: &FramePath,
    new: &ide_geom::Map,
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
    object: bool,
    lock: Option<[f64; 6]>,
) -> Result<Command, Error> {
    if object {
        draw_object_core(doc, frame, new, fill, stroke, &[], lock, true)
    } else {
        draw_on_frame_core(doc, frame, new, fill, stroke, &[], lock, true)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_on_frame_core(
    doc: &Document,
    frame: &FramePath,
    new: &ide_geom::Map,
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
    cubics: &[ide_xfl::cubics::Record],
    lock: Option<[f64; 6]>,
    hand: bool,
) -> Result<Command, Error> {
    let (list, at, mut shape, old) = merge_state(doc, frame)?;
    add_cubics(&mut shape, cubics);
    let f = fill.map_or(0, |p| {
        ide_geom::xfl::fill_style_at(&mut shape, p, &filled(new), lock)
    });
    let along = stroked(new);
    let st = stroke.map_or(0, |p| {
        ide_geom::xfl::stroke_style_over(&mut shape, p, hand.then_some(&along[..]))
    });
    let pick = |v: u32, id: u32| if v == 0 { 0 } else { id };
    let new = ide_geom::Map {
        edges: new
            .edges
            .iter()
            .map(|e| ide_geom::Edge {
                fill0: pick(e.fill0, f),
                fill1: pick(e.fill1, f),
                stroke: pick(e.stroke, st),
                ..*e
            })
            .filter(|e| e.fill0 != 0 || e.fill1 != 0 || e.stroke != 0)
            .collect(),
    };
    let result = ide_geom::ops::draw(&old, &new);
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: with_shape(list, at, shape, &result),
    })
}

/// The map of the frame's merge shape (as part selections index it), if it has one.
pub fn merge_map(doc: &Document, frame: &FramePath) -> Option<ide_geom::Map> {
    let (_, at, _, map) = merge_state(doc, frame).ok()?;
    at.map(|_| map)
}

/// The path of `frame`'s merge shape, if it has one.
pub fn merge_shape_path(doc: &Document, frame: &FramePath) -> Option<ElementPath> {
    let i = list_ref(doc, frame).flatten().and_then(merge_shape)?;
    Some(ElementPath {
        timeline: frame.timeline.clone(),
        layer: frame.layer,
        keyframe: frame.keyframe,
        element: frame.group.iter().copied().chain([i]).collect(),
    })
}

/// Whether the element at `path` is its frame's merge shape.
pub fn is_merge_shape(doc: &Document, path: &ElementPath) -> bool {
    let frame = path.frame();
    list_ref(doc, &frame).flatten().and_then(merge_shape) == path.element.last().copied()
}

/// An edit of the frame's merge shape: `f` gets its map and the shape (for styles) and
/// returns the new map, or `None` for no change.
pub fn edit_merge(
    doc: &Document,
    frame: &FramePath,
    f: impl FnOnce(&ide_geom::Map, &mut ide_model::Shape) -> Option<ide_geom::Map>,
) -> Result<Option<Command>, Error> {
    let (list, at, mut shape, old) = merge_state(doc, frame)?;
    let Some(new) = f(&old, &mut shape) else {
        return Ok(None);
    };
    Ok(Some(Command::SetElements {
        frame: frame.clone(),
        elements: with_shape(list, at, shape, &new),
    }))
}

/// A Brush stroke (`area`, from `ide_geom::ops::brush`, fill 1) painted with `paint` in `mode` onto
/// the frame's shape (checked against legacy 5.5's GUI, job m4-gui-modes). `start` is where the
/// stroke began, in twips; `part` the selected part of the frame's shape; `lock` Lock Fill's matrix
/// for a gradient or bitmap. `None` when nothing changes.
#[allow(clippy::too_many_arguments)]
pub fn brush_stroke(
    doc: &Document,
    frame: &FramePath,
    area: &ide_geom::Map,
    paint: &ide_geom::xfl::Paint,
    mode: ide_geom::ops::BrushMode,
    start: (f64, f64),
    part: Option<&ide_geom::select::Part>,
    lock: Option<[f64; 6]>,
) -> Result<Option<Command>, Error> {
    let k = ide_geom::seg::PER_TWIP as f64;
    edit_merge(doc, frame, |m, shape| {
        let segs: Vec<_> = area.edges.iter().map(|e| e.seg).collect();
        let f = ide_geom::xfl::fill_style_at(shape, paint, &segs, lock);
        let sel = part.map(|p| ide_geom::select::piece(m, p));
        let out =
            ide_geom::ops::paint_brush(m, area, f, mode, (start.0 * k, start.1 * k), sel.as_ref());
        (out != *m).then_some(out)
    })
}

/// An Eraser stroke along `points` (twips), `size` twips across, in `mode` (as
/// [`brush_stroke`]). `None` when nothing changes.
pub fn erase_stroke(
    doc: &Document,
    frame: &FramePath,
    points: &[(f64, f64)],
    size: f64,
    shape: ide_geom::ops::BrushShape,
    mode: ide_geom::ops::EraseMode,
    part: Option<&ide_geom::select::Part>,
) -> Result<Option<Command>, Error> {
    let k = ide_geom::seg::PER_TWIP as f64;
    let Some(&start) = points.first() else {
        return Ok(None);
    };
    edit_merge(doc, frame, |m, _| {
        let sel = part.map(|p| ide_geom::select::piece(m, p));
        let out = ide_geom::ops::erase_mode(
            m,
            points,
            size,
            shape,
            mode,
            (start.0 * k, start.1 * k),
            sel.as_ref(),
        );
        (out != *m).then_some(out)
    })
}

/// The Eraser's Faucet: the fill or stroke run at `p` (twips; `reach` in map units, see
/// `ide_geom::select::reach`) deleted, as a Selection click there would pick it.
pub fn faucet(
    doc: &Document,
    frame: &FramePath,
    p: (f64, f64),
    reach: f64,
) -> Result<Option<Command>, Error> {
    let k = ide_geom::seg::PER_TWIP as f64;
    edit_merge(doc, frame, |m, _| {
        let part = ide_geom::select::pick(m, (p.0 * k, p.1 * k), reach)?;
        Some(ide_geom::select::delete(m, &part))
    })
}

/// Object Drawing: `new` as a drawing object of its own on top of the frame (fill 1 /
/// stroke 1 stand for `fill` / `stroke`).
pub fn draw_object(
    doc: &Document,
    frame: &FramePath,
    new: &ide_geom::Map,
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
) -> Result<Command, Error> {
    draw_object_with(doc, frame, new, fill, stroke, &[])
}

/// As [`draw_object`], with the cubic source of what is drawn (see [`draw_on_frame_with`]).
pub fn draw_object_with(
    doc: &Document,
    frame: &FramePath,
    new: &ide_geom::Map,
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
    cubics: &[ide_xfl::cubics::Record],
) -> Result<Command, Error> {
    draw_object_core(doc, frame, new, fill, stroke, cubics, None, true)
}

#[allow(clippy::too_many_arguments)]
fn draw_object_core(
    doc: &Document,
    frame: &FramePath,
    new: &ide_geom::Map,
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
    cubics: &[ide_xfl::cubics::Record],
    lock: Option<[f64; 6]>,
    hand: bool,
) -> Result<Command, Error> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut list = f
        .elements
        .clone()
        .unwrap_or_else(|| ide_model::List::new("elements"));
    let mut shape = ide_model::Shape {
        is_drawing_object: Some(true),
        ..Default::default()
    };
    let fi = fill.map_or(0, |p| {
        ide_geom::xfl::fill_style_at(&mut shape, p, &filled(new), lock)
    });
    let along = stroked(new);
    let si = stroke.map_or(0, |p| {
        ide_geom::xfl::stroke_style_over(&mut shape, p, hand.then_some(&along[..]))
    });
    let pick = |v: u32, id: u32| if v == 0 { 0 } else { id };
    let new = ide_geom::Map {
        edges: new
            .edges
            .iter()
            .map(|e| ide_geom::Edge {
                fill0: pick(e.fill0, fi),
                fill1: pick(e.fill1, fi),
                stroke: pick(e.stroke, si),
                ..*e
            })
            .filter(|e| e.fill0 != 0 || e.fill1 != 0 || e.stroke != 0)
            .collect(),
    };
    let m = ide_geom::ops::draw(&ide_geom::Map::default(), &new);
    if m.edges.is_empty() {
        return Err(Error::Unsupported);
    }
    add_cubics(&mut shape, cubics);
    ide_geom::xfl::store(&mut shape, &m);
    list.items
        .push(ide_model::Item::Typed(PageElement::Shape(shape)));
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    })
}

/// Convert Lines to Fills: for each stroke style in `ids`, its outline style and a fill
/// style of the stroke's paint (found or added in the shape). Strokes with no width
/// (hairlines) or no paint are left alone.
fn stroke_fills(
    shape: &mut ide_model::Shape,
    ids: &[u32],
) -> Vec<(u32, ide_geom::outline::Style, u32)> {
    use ide_model::style::{Fill, FillStyle};
    let mut out = Vec::new();
    for &id in ids {
        let Some(k) = shape
            .strokes
            .as_ref()
            .and_then(|l| l.iter().find(|st| st.index == Some(id)))
            .and_then(|st| st.stroke.clone())
        else {
            continue;
        };
        let weight = k.weight.unwrap_or(1.0);
        if weight <= 0.0 || k.solid_style.as_deref() == Some("hairline") {
            continue;
        }
        let Some(fill) = k.fill.as_ref().and_then(|w| w.get()).cloned() else {
            continue;
        };
        let style = ide_geom::outline::Style::from_xfl(
            weight,
            k.caps.as_deref(),
            k.joints.as_deref(),
            k.miter_limit,
        );
        let fi = match &fill {
            Fill::Solid(c) => ide_geom::xfl::fill_style(
                shape,
                &ide_geom::xfl::Paint {
                    color: c.color.clone().unwrap_or_else(|| "#000000".into()),
                    alpha: c.alpha.unwrap_or(1.0),
                    pattern: None,
                },
            ),
            _ => {
                let list = shape
                    .fills
                    .get_or_insert_with(|| ide_model::List::new("fills"));
                let index = list.iter().filter_map(|f| f.index).max().unwrap_or(0) + 1;
                list.push(FillStyle {
                    index: Some(index),
                    fill: Some(fill),
                    ..Default::default()
                });
                index
            }
        };
        out.push((id, style, fi));
    }
    out
}

/// Convert Lines to Fills on `m`: the strokes of `edges` (all strokes if `None`) as fills.
fn convert_map(
    m: &ide_geom::Map,
    shape: &mut ide_model::Shape,
    edges: Option<&[usize]>,
) -> Option<ide_geom::Map> {
    let edges: Vec<usize> = match edges {
        Some(e) => e.to_vec(),
        None => (0..m.edges.len()).collect(),
    }
    .into_iter()
    .filter(|&i| m.edges.get(i).is_some_and(|e| e.stroke != 0))
    .collect();
    let mut ids: Vec<u32> = edges.iter().map(|&i| m.edges[i].stroke).collect();
    ids.sort_unstable();
    ids.dedup();
    let styles = stroke_fills(shape, &ids);
    if styles.is_empty() {
        return None;
    }
    Some(ide_geom::outline::convert(m, &edges, |s| {
        styles.iter().find(|t| t.0 == s).map(|t| (t.1, t.2))
    }))
}

/// Modify ▸ Shape ▸ Convert Lines to Fills on the frame's merge shape: the strokes of
/// `edges` (indices into [`merge_map`]'s edges; all strokes if `None`) become fills of
/// their colour. `None` when there is nothing to convert.
pub fn convert_lines_to_fills(
    doc: &Document,
    frame: &FramePath,
    edges: Option<&[usize]>,
) -> Result<Option<Command>, Error> {
    edit_merge(doc, frame, |m, shape| convert_map(m, shape, edges))
}

/// Convert Lines to Fills on a drawing object (or other shape element with its own
/// edges): all its strokes. `None` when it has none.
pub fn convert_lines_in_element(
    doc: &Document,
    path: &ElementPath,
) -> Result<Option<Command>, Error> {
    let Some(PageElement::Shape(s)) = element(doc, path) else {
        return Err(Error::Unsupported);
    };
    let mut shape = s.clone();
    let m = ide_geom::xfl::from_shape(&shape);
    let Some(out) = convert_map(&m, &mut shape, None) else {
        return Ok(None);
    };
    ide_geom::xfl::store(&mut shape, &out);
    Ok(Some(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Shape(shape)),
    }))
}

/// Modify ▸ Shape ▸ Expand Fill or Soften Fill Edges, with the dialog's settings
/// (distances in pixels; see `ide_geom::ops::expand_fill`, `soften_fill`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShapeOp {
    Expand {
        distance: f64,
        inset: bool,
    },
    Soften {
        distance: f64,
        steps: u32,
        inset: bool,
    },
    /// Modify ▸ Shape ▸ Smooth and Straighten (`ide_geom::simplify`).
    Smooth,
    Straighten,
    /// Modify ▸ Shape ▸ Optimize: strength 0–100, and whether to repeat it until nothing
    /// changes ("Use multiple passes").
    Optimize {
        strength: f64,
        multiple: bool,
    },
    /// Modify ▸ Shape ▸ Advanced Smooth…: corners under `below` / over `above` degrees (a box
    /// unticked: `None`), at strength 0–100.
    AdvancedSmooth {
        below: Option<f64>,
        above: Option<f64>,
        strength: f64,
    },
    /// Modify ▸ Shape ▸ Advanced Straighten… at strength 0–100.
    AdvancedStraighten {
        strength: f64,
    },
}

/// `op` on `m` (of `shape`): on the fills of `part`, or with none, all its fills. `None`
/// when there are no fills to change.
fn shape_op_map(
    m: &ide_geom::Map,
    shape: &mut ide_model::Shape,
    part: Option<&ide_geom::select::Part>,
    op: ShapeOp,
) -> Option<ide_geom::Map> {
    if let ShapeOp::Optimize { strength, .. } = op {
        // One pass: legacy 5.5 gives the same with multiple passes.
        let edges = selected_edges(m, part);
        let (out, recs) = ide_geom::simplify::optimize(m, &edges, strength);
        add_cubics(shape, &recs);
        return (out != *m).then_some(out);
    }
    if matches!(
        op,
        ShapeOp::Smooth
            | ShapeOp::Straighten
            | ShapeOp::AdvancedSmooth { .. }
            | ShapeOp::AdvancedStraighten { .. }
    ) {
        let edges = selected_edges(m, part);
        let out = match op {
            ShapeOp::Smooth => ide_geom::simplify::smooth(m, &edges),
            ShapeOp::AdvancedSmooth {
                below,
                above,
                strength,
            } => ide_geom::simplify::advanced_smooth(m, &edges, below, above, strength),
            ShapeOp::AdvancedStraighten { strength } => {
                ide_geom::simplify::advanced_straighten(m, &edges, strength)
            }
            _ => ide_geom::simplify::straighten(m, &edges),
        };
        return (out != *m).then_some(out);
    }
    let (sel, base) = match part {
        Some(p) => {
            let fills_only = ide_geom::select::Part {
                strokes: Vec::new(),
                ..p.clone()
            };
            (
                ide_geom::select::piece(m, p),
                ide_geom::select::delete(m, &fills_only),
            )
        }
        None => {
            let mut base = m.clone();
            for e in &mut base.edges {
                e.fill0 = 0;
                e.fill1 = 0;
            }
            base.edges.retain(|e| e.stroke != 0);
            (m.clone(), base)
        }
    };
    if !sel.edges.iter().any(|e| e.fill0 != 0 || e.fill1 != 0) {
        return None;
    }
    Some(match op {
        ShapeOp::Expand { distance, inset } => {
            ide_geom::ops::expand_fill(&base, &sel, distance * 20.0, inset)
        }
        ShapeOp::Soften {
            distance,
            steps,
            inset,
        } => ide_geom::ops::soften_fill(&base, &sel, distance * 20.0, steps, inset, |f, a| {
            alpha_style(shape, f, a)
        }),
        ShapeOp::Smooth
        | ShapeOp::Straighten
        | ShapeOp::Optimize { .. }
        | ShapeOp::AdvancedSmooth { .. }
        | ShapeOp::AdvancedStraighten { .. } => unreachable!(),
    })
}

/// The edges a selected part covers: picked strokes and fill outlines, edges inside a Lasso
/// area; with no part, all of them.
fn selected_edges(m: &ide_geom::Map, part: Option<&ide_geom::select::Part>) -> Vec<usize> {
    match part {
        None => (0..m.edges.len()).collect(),
        Some(p) => {
            let mut v: Vec<usize> = p.strokes.clone();
            v.extend(p.sides.iter().map(|h| h.edge));
            if let Some(r) = &p.region {
                let faces = r.faces();
                v.extend(
                    (0..m.edges.len()).filter(|&i| {
                        ide_geom::ops::fill_at(r, &faces, m.edges[i].seg.eval(0.5)) != 0
                    }),
                );
            }
            v.sort_unstable();
            v.dedup();
            v
        }
    }
}

/// Fill style `f` of `shape` at `alpha` times its own (legacy 5.5 writes alpha as a whole 255th,
/// rounded down): an equal style reused, else a new one. Gradient and bitmap fills stay as they
/// are.
fn alpha_style(shape: &mut ide_model::Shape, f: u32, alpha: f64) -> u32 {
    use ide_model::style::{Fill, FillStyle};
    let list = shape
        .fills
        .get_or_insert_with(|| ide_model::List::new("fills"));
    let Some(Fill::Solid(c)) = list
        .iter()
        .find(|s| s.index == Some(f))
        .and_then(|s| s.fill.clone())
    else {
        return f;
    };
    let a = (c.alpha.unwrap_or(1.0) * alpha * 255.0).floor() / 255.0;
    let fill = Fill::Solid(ide_model::style::SolidColor {
        alpha: (a < 1.0).then_some(a),
        ..c
    });
    if let Some(i) = list
        .iter()
        .find(|s| s.fill.as_ref() == Some(&fill))
        .and_then(|s| s.index)
    {
        return i;
    }
    let j = list.iter().filter_map(|s| s.index).max().unwrap_or(0) + 1;
    list.push(FillStyle {
        index: Some(j),
        fill: Some(fill),
        ..Default::default()
    });
    j
}

/// [`ShapeOp`] on the frame's merge shape: on the fills of `part`, or with none, all of
/// them. `None` when there are no fills.
pub fn shape_op(
    doc: &Document,
    frame: &FramePath,
    part: Option<&ide_geom::select::Part>,
    op: ShapeOp,
) -> Result<Option<Command>, Error> {
    edit_merge(doc, frame, |m, shape| shape_op_map(m, shape, part, op))
}

/// [`ShapeOp`] on all the fills of a drawing object (or other shape element) at `path`.
pub fn shape_op_in_element(
    doc: &Document,
    path: &ElementPath,
    op: ShapeOp,
) -> Result<Option<Command>, Error> {
    let Some(PageElement::Shape(s)) = element(doc, path) else {
        return Err(Error::Unsupported);
    };
    let mut shape = s.clone();
    let m = baked_map(&mut shape);
    let Some(out) = shape_op_map(&m, &mut shape, None, op) else {
        return Ok(None);
    };
    ide_geom::xfl::store(&mut shape, &out);
    Ok(Some(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Shape(shape)),
    }))
}

/// A shape's map with its matrix (if any) applied, and the shape without it.
fn baked_map(shape: &mut ide_model::Shape) -> ide_geom::Map {
    let mut map = ide_geom::xfl::from_shape(shape);
    if let Some(m) = shape
        .matrix
        .take()
        .and_then(|w| w.get().map(Matrix::values))
    {
        let m = [m[0], m[1], m[2], m[3], m[4] * 20.0, m[5] * 20.0];
        map = ide_geom::ops::transform(&map, m);
    }
    map
}

/// `src`'s fill and stroke styles added to `dst` (an equal one reused): the new index for
/// each of `src`'s.
fn import_styles(
    dst: &mut ide_model::Shape,
    src: &ide_model::Shape,
) -> (HashMap<u32, u32>, HashMap<u32, u32>) {
    let mut fills = HashMap::new();
    let mut strokes = HashMap::new();
    if let Some(l) = &src.fills {
        let d = dst
            .fills
            .get_or_insert_with(|| ide_model::List::new("fills"));
        for f in l.iter() {
            let Some(i) = f.index else { continue };
            let found = d.iter().find(|g| g.fill == f.fill).and_then(|g| g.index);
            let j = found.unwrap_or_else(|| {
                let j = d.iter().filter_map(|g| g.index).max().unwrap_or(0) + 1;
                d.push(ide_model::style::FillStyle {
                    index: Some(j),
                    ..f.clone()
                });
                j
            });
            fills.insert(i, j);
        }
    }
    if let Some(l) = &src.strokes {
        let d = dst
            .strokes
            .get_or_insert_with(|| ide_model::List::new("strokes"));
        for st in l.iter() {
            let Some(i) = st.index else { continue };
            let found = d
                .iter()
                .find(|g| g.stroke == st.stroke)
                .and_then(|g| g.index);
            let j = found.unwrap_or_else(|| {
                let j = d.iter().filter_map(|g| g.index).max().unwrap_or(0) + 1;
                d.push(ide_model::style::StrokeStyle {
                    index: Some(j),
                    ..st.clone()
                });
                j
            });
            strokes.insert(i, j);
        }
    }
    (fills, strokes)
}

/// `list` (a frame's elements) with the raw shape `src` merged into the frame's merge shape,
/// drawn on top of it as drawing does.
fn merged(
    list: ide_model::List<PageElement>,
    src: &ide_model::Shape,
) -> Option<ide_model::List<PageElement>> {
    let at = merge_shape(&list);
    let mut dst = match at.map(|i| &list.items[i]) {
        Some(ide_model::Item::Typed(PageElement::Shape(s))) => s.clone(),
        _ => ide_model::Shape::default(),
    };
    let old = baked_map(&mut dst);
    let mut src = src.clone();
    let new = baked_map(&mut src);
    let new = restyled(&mut dst, &src, &new);
    let result = ide_geom::ops::draw(&old, &new);
    with_shape(list, at, dst, &result)
}

/// `map` (of `src`) with its styles moved into `dst` (see [`import_styles`]).
fn restyled(
    dst: &mut ide_model::Shape,
    src: &ide_model::Shape,
    map: &ide_geom::Map,
) -> ide_geom::Map {
    let (f, st) = import_styles(dst, src);
    let pick = |m: &HashMap<u32, u32>, v: u32| {
        if v == 0 {
            0
        } else {
            m.get(&v).copied().unwrap_or(0)
        }
    };
    ide_geom::Map {
        edges: map
            .edges
            .iter()
            .map(|e| ide_geom::Edge {
                fill0: pick(&f, e.fill0),
                fill1: pick(&f, e.fill1),
                stroke: pick(&st, e.stroke),
                ..*e
            })
            .collect(),
    }
}

/// Modify ▸ Combine Objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    Union,
    Intersect,
    Punch,
    Crop,
}

/// Modify ▸ Combine Objects on the frame's elements `which` (drawing objects; Union also takes the
/// merge shape), as legacy 5.5 does it:
/// - Union: all of them drawn into one drawing object in stacking order (the upper covering
///   the lower, as merge drawing does), put on top of the frame;
/// - Intersect: the topmost's fills where all of them overlap, its whole outline stroked with
///   its stroke (if it has one), in the topmost's place;
/// - Punch: the topmost removed, and its filled area cut out of each of the others (cuts get
///   no stroke);
/// - Crop: the topmost removed, and each of the others cut down to its filled area.
///
/// Objects left empty are removed.
pub fn combine(
    doc: &Document,
    frame: &FramePath,
    which: &[usize],
    op: Combine,
) -> Result<Command, Error> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut list = f.elements.clone().ok_or(Error::NoElement)?;
    let mut idx: Vec<usize> = which
        .iter()
        .copied()
        .filter(|&i| match list.items.get(i) {
            Some(ide_model::Item::Typed(PageElement::Shape(s))) => {
                op == Combine::Union || s.is_drawing_object == Some(true)
            }
            _ => false,
        })
        .collect();
    idx.sort_unstable();
    idx.dedup();
    let need = if op == Combine::Union { 1 } else { 2 };
    if idx.len() < need {
        return Err(Error::Unsupported);
    }
    let shape_at = |list: &ide_model::List<PageElement>, i: usize| match &list.items[i] {
        ide_model::Item::Typed(PageElement::Shape(s)) => s.clone(),
        _ => unreachable!(),
    };
    let top = *idx.last().unwrap();
    // New contents for some of the elements (None: remove it).
    let mut set: Vec<(usize, Option<ide_model::Shape>)> = Vec::new();
    match op {
        Combine::Union => {
            let mut out = ide_model::Shape {
                is_drawing_object: Some(true),
                ..Default::default()
            };
            let mut map = ide_geom::Map::default();
            for &i in &idx {
                let mut s = shape_at(&list, i);
                let m = baked_map(&mut s);
                let m = restyled(&mut out, &s, &m);
                map = ide_geom::ops::draw(&map, &m);
                set.push((i, None));
            }
            ide_geom::xfl::store(&mut out, &map);
            apply_set(&mut list, set);
            if !map.edges.is_empty() {
                list.items
                    .push(ide_model::Item::Typed(PageElement::Shape(out)));
            }
        }
        Combine::Intersect => {
            let mut t = shape_at(&list, top);
            let mut map = baked_map(&mut t);
            let stroke = map.edges.iter().map(|e| e.stroke).find(|&s| s != 0);
            for &i in &idx[..idx.len() - 1] {
                let mut s = shape_at(&list, i);
                let region = baked_map(&mut s);
                map = ide_geom::ops::clip(&map, &region, true);
                set.push((i, None));
            }
            if let Some(st) = stroke {
                for e in &mut map.edges {
                    if (e.fill0 != 0) != (e.fill1 != 0) && e.stroke == 0 {
                        e.stroke = st;
                    }
                }
            }
            let keep = !map.edges.is_empty();
            ide_geom::xfl::store(&mut t, &map);
            set.push((top, keep.then_some(t)));
            apply_set(&mut list, set);
        }
        Combine::Punch | Combine::Crop => {
            let mut t = shape_at(&list, top);
            let region = baked_map(&mut t);
            set.push((top, None));
            for &i in &idx[..idx.len() - 1] {
                let mut s = shape_at(&list, i);
                let m = baked_map(&mut s);
                let m = ide_geom::ops::clip(&m, &region, op == Combine::Crop);
                let keep = !m.edges.is_empty();
                ide_geom::xfl::store(&mut s, &m);
                set.push((i, keep.then_some(s)));
            }
            apply_set(&mut list, set);
        }
    }
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    })
}

/// Replaces (Some) or removes (None) shapes at the given element indices.
fn apply_set(
    list: &mut ide_model::List<PageElement>,
    mut set: Vec<(usize, Option<ide_model::Shape>)>,
) {
    set.sort_by_key(|(i, _)| std::cmp::Reverse(*i));
    for (i, s) in set {
        match s {
            Some(s) => list.items[i] = ide_model::Item::Typed(PageElement::Shape(s)),
            None => {
                list.items.remove(i);
            }
        }
    }
}

/// Modify ▸ Group: the frame's elements `which` (indices) as one `DOMGroup`, members in their
/// stacking order, put on top of the frame (as legacy 5.5 groups: the group of the two lower
/// objects goes above the third).
/// The frame's merge shape may be among them: it goes into the group as a raw shape.
pub fn group(doc: &Document, frame: &FramePath, which: &[usize]) -> Result<Command, Error> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut list = f.elements.clone().ok_or(Error::NoElement)?;
    let mut idx: Vec<usize> = which
        .iter()
        .copied()
        .filter(|&i| i < list.items.len())
        .collect();
    idx.sort_unstable();
    idx.dedup();
    if idx.is_empty() {
        return Err(Error::NoElement);
    }
    let mut members = ide_model::List::new("members");
    for &i in &idx {
        members.items.push(list.items[i].clone());
    }
    for &i in idx.iter().rev() {
        list.items.remove(i);
    }
    list.items.push(ide_model::Item::Typed(PageElement::Group(
        ide_model::element::Group {
            members: Some(members),
            ..Default::default()
        },
    )));
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    })
}

/// What a selection of elements and parts of merge shapes comes to: per frame (one timeline),
/// the chosen elements' indices.
pub type Chosen = Vec<(FramePath, Vec<usize>)>;

/// Lifts the selected `parts` into floating shapes ([`float_part`]), so that a mixed
/// selection is one of elements: the commands done, the document after them and every
/// frame's chosen elements, the lifted shapes among them.
pub fn lift_parts(
    doc: &Document,
    elements: &[(FramePath, Vec<usize>)],
    parts: &[(FramePath, ide_geom::select::Part)],
) -> Result<(Vec<Command>, Document, Chosen), Error> {
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    let mut sel: Chosen = elements.to_vec();
    for (frame, part) in parts {
        let len = |d: &Document| list_ref(d, frame).flatten().map_or(0, |l| l.items.len());
        let before = len(&work);
        let (c, at) = float_part(&work, frame, Some(part))?;
        apply(&mut work, &c)?;
        cmds.push(c);
        let shifted = len(&work) > before;
        match sel.iter_mut().find(|(f, _)| f == frame) {
            Some((_, w)) => {
                for i in w.iter_mut().filter(|i| shifted && **i >= at) {
                    *i += 1;
                }
                w.push(at);
                w.sort_unstable();
                w.dedup();
            }
            None => sel.push((frame.clone(), vec![at])),
        }
    }
    Ok((cmds, work, sel))
}

/// Modify ▸ Group of a whole selection, as legacy 5.5: one group for each frame, its selected part
/// of the merge shape at the bottom. Also the groups' places.
pub fn group_selection(
    doc: &Document,
    elements: &[(FramePath, Vec<usize>)],
    parts: &[(FramePath, ide_geom::select::Part)],
) -> Result<(Command, Vec<(FramePath, usize)>), Error> {
    let (mut cmds, mut work, sel) = lift_parts(doc, elements, parts)?;
    let mut groups = Vec::new();
    for (frame, which) in sel.iter().filter(|(_, w)| !w.is_empty()) {
        let mut c = group(&work, frame, which)?;
        let mut at = 0;
        if let Command::SetElements {
            elements: Some(list),
            ..
        } = &mut c
        {
            at = list.items.len() - 1;
            if let Some(ide_model::Item::Typed(PageElement::Group(g))) = list.items.last_mut() {
                for m in g.members.iter_mut().flat_map(|m| m.items.iter_mut()) {
                    if let ide_model::Item::Typed(PageElement::Shape(s)) = m {
                        s.is_floating = None;
                    }
                }
            }
        }
        apply(&mut work, &c)?;
        cmds.push(c);
        groups.push((frame.clone(), at));
    }
    if groups.is_empty() {
        return Err(Error::NoElement);
    }
    let cmd = match cmds.len() {
        1 => cmds.remove(0),
        _ => Command::Batch(cmds),
    };
    Ok((cmd, groups))
}

/// Lifts `part` of the frame's merge shape (all of it with `None`) into a floating shape just above
/// what remains, as legacy 5.5 does when a raw-shape selection is moved or transformed (draw.jsfl
/// move_*, tr_*_raw): it keeps its edges, takes later moves and transforms in its matrix, and stays
/// apart (`isFloating`) until deselected ([`drop_floating`]). Returns the command and the floating
/// shape's index.
pub fn float_part(
    doc: &Document,
    frame: &FramePath,
    part: Option<&ide_geom::select::Part>,
) -> Result<(Command, usize), Error> {
    let (list, at, shape, map) = merge_state(doc, frame)?;
    let at = at.ok_or(Error::NoElement)?;
    let (rest, piece) = match part {
        Some(p) => (
            ide_geom::select::delete(&map, p),
            ide_geom::select::piece(&map, p),
        ),
        None => (ide_geom::Map::default(), map.clone()),
    };
    if piece.edges.is_empty() {
        return Err(Error::NoElement);
    }
    let mut floating = ide_model::Shape {
        fills: shape.fills.clone(),
        strokes: shape.strokes.clone(),
        is_floating: Some(true),
        ..Default::default()
    };
    ide_geom::xfl::store(&mut floating, &piece);
    let i = if rest.edges.is_empty() { at } else { at + 1 };
    let mut list = with_shape(list, Some(at), shape, &rest)
        .unwrap_or_else(|| ide_model::List::new("elements"));
    list.items
        .insert(i, ide_model::Item::Typed(PageElement::Shape(floating)));
    Ok((
        Command::SetElements {
            frame: frame.clone(),
            elements: Some(list),
        },
        i,
    ))
}

/// The frame's merge shape as it is (for [`drop_floating`]'s style order).
pub fn merge_shape_of(doc: &Document, frame: &FramePath) -> Option<ide_model::Shape> {
    let (_, at, shape, _) = merge_state(doc, frame).ok()?;
    at.map(|_| shape)
}

/// `shape`'s fill and stroke styles put in the order equal styles have in `order` (others
/// after), its edges renumbered to match.
fn reorder_styles(shape: &mut ide_model::Shape, order: &ide_model::Shape) {
    let map = ide_geom::xfl::from_shape(shape);
    let rank = |list: &Option<ide_model::List<ide_model::style::FillStyle>>,
                key: &ide_model::style::FillStyle| {
        list.iter()
            .flat_map(|l| l.iter())
            .position(|f| f.fill == key.fill)
            .unwrap_or(usize::MAX)
    };
    let srank = |list: &Option<ide_model::List<ide_model::style::StrokeStyle>>,
                 key: &ide_model::style::StrokeStyle| {
        list.iter()
            .flat_map(|l| l.iter())
            .position(|f| f.stroke == key.stroke)
            .unwrap_or(usize::MAX)
    };
    let mut fills: Vec<ide_model::style::FillStyle> =
        shape.fills.iter().flat_map(|l| l.iter()).cloned().collect();
    let mut strokes: Vec<ide_model::style::StrokeStyle> = shape
        .strokes
        .iter()
        .flat_map(|l| l.iter())
        .cloned()
        .collect();
    fills.sort_by_key(|f| rank(&order.fills, f));
    strokes.sort_by_key(|f| srank(&order.strokes, f));
    let fmap: HashMap<u32, u32> = fills
        .iter()
        .enumerate()
        .map(|(k, f)| (f.index.unwrap_or(0), k as u32 + 1))
        .collect();
    let smap: HashMap<u32, u32> = strokes
        .iter()
        .enumerate()
        .map(|(k, f)| (f.index.unwrap_or(0), k as u32 + 1))
        .collect();
    let pick = |m: &HashMap<u32, u32>, v: u32| {
        if v == 0 {
            0
        } else {
            m.get(&v).copied().unwrap_or(0)
        }
    };
    let map = ide_geom::Map {
        edges: map
            .edges
            .iter()
            .map(|e| ide_geom::Edge {
                fill0: pick(&fmap, e.fill0),
                fill1: pick(&fmap, e.fill1),
                stroke: pick(&smap, e.stroke),
                ..*e
            })
            .collect(),
    };
    for (k, f) in fills.iter_mut().enumerate() {
        f.index = Some(k as u32 + 1);
    }
    for (k, f) in strokes.iter_mut().enumerate() {
        f.index = Some(k as u32 + 1);
    }
    if let Some(l) = shape.fills.as_mut() {
        l.items = fills.into_iter().map(ide_model::Item::Typed).collect();
    }
    if let Some(l) = shape.strokes.as_mut() {
        l.items = strokes.into_iter().map(ide_model::Item::Typed).collect();
    }
    ide_geom::xfl::store(shape, &map);
}

/// Deselecting: the frame's floating shapes merge into its merge shape, their matrices baked into
/// their edges, drawn on top in order. `None` when there are none. With `order` (the merge shape as
/// it was before the lift), the styles come back in its order, as legacy 5.5 numbers them
/// (move_onto_drop, move_out_of_drop).
pub fn drop_floating(
    doc: &Document,
    frame: &FramePath,
    order: Option<&ide_model::Shape>,
) -> Result<Option<Command>, Error> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let Some(mut list) = f.elements.clone() else {
        return Ok(None);
    };
    let mut floats = Vec::new();
    list.items.retain(|it| match it {
        ide_model::Item::Typed(PageElement::Shape(s)) if s.is_floating == Some(true) => {
            floats.push(s.clone());
            false
        }
        _ => true,
    });
    if floats.is_empty() {
        return Ok(None);
    }
    let mut out = Some(list);
    for mut s in floats {
        s.is_floating = None;
        s.selected = None;
        if let Some(m) = s.matrix.take().and_then(|w| w.get().map(Matrix::values)) {
            transform_edges(&mut s, m);
        }
        out = merged(out.unwrap_or_else(|| ide_model::List::new("elements")), &s);
    }
    if let (Some(order), Some(list)) = (order, out.as_mut())
        && let Some(i) = merge_shape(list)
        && let ide_model::Item::Typed(PageElement::Shape(sh)) = &mut list.items[i]
    {
        reorder_styles(sh, order);
    }
    Ok(Some(Command::SetElements {
        frame: frame.clone(),
        elements: out,
    }))
}

/// An ActionScript 2.0 (or 1.0) document has no 3D: legacy 5.5 opens its clips flat, without their
/// `matrix3D` (their turn and centre stay stored), and draws and saves them so. Whether any
/// changed.
pub fn flatten_3d_on_open(doc: &mut Document) -> bool {
    let as2 = doc
        .publish_settings
        .as_ref()
        .is_some_and(|x| crate::publish_settings::script(x) < 3);
    if !as2 {
        return false;
    }
    fn walk(list: &mut ide_model::List<PageElement>) -> bool {
        let mut changed = false;
        for e in list.iter_mut() {
            match e {
                PageElement::SymbolInstance(i) if i.matrix_3d.is_some() => {
                    i.matrix_3d = None;
                    changed = true;
                }
                PageElement::Group(g) => {
                    if let Some(m) = g.members.as_mut() {
                        changed |= walk(m);
                    }
                }
                _ => {}
            }
        }
        changed
    }
    let mut timelines: Vec<TimelineRef> =
        (0..doc.scenes().count()).map(TimelineRef::Scene).collect();
    timelines.extend(
        doc.symbols
            .values()
            .filter_map(|s| s.item.name.clone())
            .map(TimelineRef::Symbol),
    );
    let mut changed = false;
    for tl in timelines {
        let Some(t) = doc.timeline_mut(&tl) else {
            continue;
        };
        for l in t.layers.iter_mut().flat_map(|l| l.iter_mut()) {
            for f in l.frames.iter_mut().flat_map(|f| f.iter_mut()) {
                if let Some(e) = f.elements.as_mut() {
                    changed |= walk(e);
                }
            }
        }
    }
    changed
}

/// Classic tweens with Snap put on their motion guides as legacy 5.5 opens a file
/// ([`ide_tween::xfl::snap_to_guide`]). Whether any instance moved.
pub fn snap_classic_on_open(doc: &mut Document) -> bool {
    let mut timelines: Vec<TimelineRef> =
        (0..doc.scenes().count()).map(TimelineRef::Scene).collect();
    timelines.extend(
        doc.symbols
            .values()
            .filter_map(|s| s.item.name.clone())
            .map(TimelineRef::Symbol),
    );
    let mut changed = false;
    for tl in timelines {
        let Some(t) = doc.timeline_mut(&tl) else {
            continue;
        };
        let Some(layers) = t.layers.as_mut() else {
            continue;
        };
        let guides: Vec<Option<ide_model::Layer>> = layers
            .iter()
            .map(|l| (l.layer_type.as_deref() == Some("guide")).then(|| l.clone()))
            .collect();
        for l in layers.iter_mut() {
            let Some(g) = l
                .parent_layer_index
                .and_then(|p| guides.get(p as usize))
                .and_then(Option::as_ref)
            else {
                continue;
            };
            changed |= ide_tween::xfl::snap_to_guide(l, g);
        }
    }
    changed
}

/// A document opened with floating shapes (saved while raw shapes were lifted, `isFloating`): each
/// merged into its keyframe's shape, as legacy 5.5 merges them when they are deselected (it opens
/// them still selected; nothing is selected here at open). `None` when there are none.
pub fn drop_all_floating(doc: &Document) -> Result<Option<Command>, Error> {
    let mut timelines: Vec<TimelineRef> =
        (0..doc.scenes().count()).map(TimelineRef::Scene).collect();
    timelines.extend(
        doc.symbols
            .values()
            .filter_map(|s| s.item.name.clone())
            .map(TimelineRef::Symbol),
    );
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    for tl in timelines {
        let Some(t) = doc.timeline(&tl) else { continue };
        for (layer, l) in t.layers.iter().flat_map(|l| l.iter()).enumerate() {
            for (keyframe, f) in l.frames.iter().flat_map(|f| f.iter()).enumerate() {
                let floats =
                    f.elements.iter().flat_map(|e| e.iter()).any(
                        |it| matches!(it, PageElement::Shape(s) if s.is_floating == Some(true)),
                    );
                if !floats {
                    continue;
                }
                let frame = FramePath {
                    timeline: tl.clone(),
                    layer,
                    keyframe,
                    group: Vec::new(),
                };
                if let Some(c) = drop_floating(&work, &frame, None)? {
                    apply(&mut work, &c)?;
                    cmds.push(c);
                }
            }
        }
    }
    Ok(match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(Command::Batch(cmds)),
    })
}

/// Edit ▸ Copy of a selected piece of the frame's shape: the piece as a raw shape (not a
/// drawing object) with the frame shape's styles, for pasting into a frame's shape.
pub fn copy_part(
    doc: &Document,
    frame: &FramePath,
    part: &ide_geom::select::Part,
) -> Result<PageElement, Error> {
    let (_, _, shape, map) = merge_state(doc, frame)?;
    let piece = ide_geom::select::piece(&map, part);
    if piece.edges.is_empty() {
        return Err(Error::NoElement);
    }
    let mut out = ide_model::Shape {
        fills: shape.fills.clone(),
        strokes: shape.strokes.clone(),
        ..Default::default()
    };
    ide_geom::xfl::store(&mut out, &piece);
    Ok(PageElement::Shape(out))
}

/// An element's bounds with its strokes (pixels: left, top, right, bottom): the bounds without them
/// grown by half the widest stroke weight in it, as Modify ▸ Document's Match ▸ Contents measures
/// (1 px strokes round 100–450 give 99.5–450.5).
pub fn stroked_bounds(doc: &Document, path: &ElementPath) -> Option<(f64, f64, f64, f64)> {
    let e = element(doc, path)?;
    let b = symbol::element_bounds(doc, e, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0)?;
    let h = widest_stroke(doc, e, 0) / 2.0;
    Some((b.0 - h, b.1 - h, b.2 + h, b.3 + h))
}

/// The widest stroke weight in an element (pixels), through groups and symbols.
pub fn widest_stroke(doc: &Document, e: &PageElement, depth: u32) -> f64 {
    let stroke = |k: &ide_model::style::Stroke| {
        if k.solid_style.as_deref() == Some("hairline") {
            0.0
        } else {
            k.weight.unwrap_or(1.0)
        }
    };
    match e {
        PageElement::Shape(s) => s
            .strokes
            .iter()
            .flat_map(ide_model::List::iter)
            .filter_map(|st| st.stroke.as_ref())
            .map(stroke)
            .fold(0.0, f64::max),
        PageElement::Primitive(p) => p.stroke.as_ref().and_then(|w| w.get()).map_or(0.0, stroke),
        PageElement::Group(g) => g
            .members
            .iter()
            .flat_map(ide_model::List::iter)
            .map(|x| widest_stroke(doc, x, depth))
            .fold(0.0, f64::max),
        PageElement::SymbolInstance(i) if depth < 32 => i
            .library_item_name
            .as_deref()
            .and_then(|n| doc.timeline(&TimelineRef::Symbol(n.to_owned())))
            .map_or(0.0, |tl| {
                let Some(_inside) = ide_model::nest::Inside::enter("widest stroke", tl) else {
                    return 0.0;
                };
                tl.layers
                    .iter()
                    .flat_map(ide_model::List::iter)
                    .flat_map(|l| l.frames.iter().flat_map(ide_model::List::iter))
                    .flat_map(|f| f.elements.iter().flat_map(ide_model::List::iter))
                    .map(|x| widest_stroke(doc, x, depth + 1))
                    .fold(0.0, f64::max)
            }),
        _ => 0.0,
    }
}

/// The bounds of elements (pixels: left, top, right, bottom), as Convert to Symbol measures
/// them.
pub fn elements_bounds(doc: &Document, elements: &[PageElement]) -> Option<(f64, f64, f64, f64)> {
    let ident = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    elements.iter().fold(None, |r, e| {
        match (r, symbol::element_bounds(doc, e, ident, 0)) {
            (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))),
            (a, b) => a.or(b),
        }
    })
}

/// Edit ▸ Paste: `elements` (as copied) onto a frame, moved by (`dx`, `dy`) pixels: raw
/// shapes merge into the frame's shape, the rest go on top. Returns the command and the
/// indices of the elements added on top (the pasted selection).
pub fn paste_elements(
    doc: &Document,
    frame: &FramePath,
    elements: &[PageElement],
    by: (f64, f64),
) -> Result<(Command, Vec<usize>), Error> {
    let (c, added, _) = paste_pieces(doc, frame, elements, by, false)?;
    Ok((c, added))
}

/// [`paste_elements`], and the raw shapes as pasted (to select what they became, with
/// [`ide_geom::select::reselect`]); with `floating` those stay apart on top instead, among the
/// added elements, as legacy 5.5 leaves them until deselected ([`drop_floating`]).
pub fn paste_pieces(
    doc: &Document,
    frame: &FramePath,
    elements: &[PageElement],
    (dx, dy): (f64, f64),
    floating: bool,
) -> Result<(Command, Vec<usize>, Vec<ide_geom::Map>), Error> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut work = doc.clone();
    let mut list = f
        .elements
        .clone()
        .unwrap_or_else(|| ide_model::List::new("elements"));
    // Each element moved by Translate on a scratch frame of its own.
    let mut moved = Vec::new();
    for e in elements {
        let scratch = FramePath {
            timeline: frame.timeline.clone(),
            layer: frame.layer,
            keyframe: frame.keyframe,
            group: frame.group.clone(),
        };
        let mut one = ide_model::List::new("elements");
        one.items.push(ide_model::Item::Typed(e.clone()));
        apply(
            &mut work,
            &Command::SetElements {
                frame: scratch.clone(),
                elements: Some(one),
            },
        )?;
        if dx != 0.0 || dy != 0.0 {
            apply(
                &mut work,
                &Command::Translate {
                    path: ElementPath {
                        timeline: scratch.timeline.clone(),
                        layer: scratch.layer,
                        keyframe: scratch.keyframe,
                        element: vec![0],
                    },
                    dx,
                    dy,
                },
            )?;
        }
        if let Some(ide_model::Item::Typed(x)) = list_ref(&work, &scratch)
            .flatten()
            .and_then(|l| l.items.first())
        {
            moved.push(x.clone());
        }
    }
    let mut added = Vec::new();
    let mut raw = Vec::new();
    for e in moved {
        match e {
            PageElement::Shape(s) if s.is_drawing_object != Some(true) && !floating => {
                raw.push(s);
            }
            mut other => {
                if let PageElement::Shape(s) = &mut other
                    && s.is_drawing_object != Some(true)
                {
                    s.is_floating = Some(true);
                }
                added.push(list.items.len());
                list.items.push(ide_model::Item::Typed(other));
            }
        }
    }
    let mut out = Some(list);
    for s in &raw {
        out = merged(out.unwrap_or_else(|| ide_model::List::new("elements")), s);
    }
    // A merge shape added below the frame's elements moves them up one.
    if !raw.is_empty() {
        let before = f.elements.as_ref().map_or(0, |l| l.items.len());
        let after = out.as_ref().map_or(0, |l| l.items.len());
        let shift = after - before - added.len();
        for a in &mut added {
            *a += shift;
        }
    }
    Ok((
        Command::SetElements {
            frame: frame.clone(),
            elements: out,
        },
        added,
        raw.iter().map(ide_geom::xfl::from_shape).collect(),
    ))
}

/// Modify ▸ Group on a selected part of the frame's merge shape: the part cut out and put in a
/// group on top (legacy 5.5 scenario gr_part).
pub fn group_part(
    doc: &Document,
    frame: &FramePath,
    part: &ide_geom::select::Part,
) -> Result<Command, Error> {
    let (list, at, shape, map) = merge_state(doc, frame)?;
    let rest = ide_geom::select::delete(&map, part);
    let piece = ide_geom::select::piece(&map, part);
    if piece.edges.is_empty() {
        return Err(Error::NoElement);
    }
    let mut member = ide_model::Shape {
        fills: shape.fills.clone(),
        strokes: shape.strokes.clone(),
        ..Default::default()
    };
    ide_geom::xfl::store(&mut member, &piece);
    let mut list =
        with_shape(list, at, shape, &rest).unwrap_or_else(|| ide_model::List::new("elements"));
    let mut members = ide_model::List::new("members");
    members
        .items
        .push(ide_model::Item::Typed(PageElement::Shape(member)));
    list.items.push(ide_model::Item::Typed(PageElement::Group(
        ide_model::element::Group {
            members: Some(members),
            ..Default::default()
        },
    )));
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    })
}

/// Modify ▸ Ungroup (and Break Apart on a group): the group's members back on the frame where it
/// was, in order; raw shapes among them merge into the frame's shape (legacy 5.5 leaves them
/// floating until deselected, then merges them).
pub fn ungroup(doc: &Document, frame: &FramePath, index: usize) -> Result<Command, Error> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut list = f.elements.clone().ok_or(Error::NoElement)?;
    let Some(ide_model::Item::Typed(PageElement::Group(g))) = list.items.get(index).cloned() else {
        return Err(Error::Unsupported);
    };
    list.items.remove(index);
    let mut raw = Vec::new();
    let mut at = index;
    for it in g.members.map(|m| m.items).unwrap_or_default() {
        match it {
            ide_model::Item::Typed(PageElement::Shape(s)) if s.is_drawing_object != Some(true) => {
                raw.push(s)
            }
            other => {
                list.items.insert(at, other);
                at += 1;
            }
        }
    }
    let mut out = Some(list);
    for s in &raw {
        out = merged(out.unwrap_or_else(|| ide_model::List::new("elements")), s);
    }
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: out,
    })
}

/// Modify ▸ Break Apart: a drawing object merges into the frame's shape, drawn on top of it (legacy
/// 5.5 scenario ba_object); a group comes apart as Ungroup does (ba_group); a rectangle or oval
/// primitive becomes its outline in the frame's shape. Symbol instances and bitmaps too (see
/// [`break_apart_with`]); text needs fonts.
pub fn break_apart(doc: &Document, frame: &FramePath, index: usize) -> Result<Command, Error> {
    break_apart_with(doc, frame, index, None)
}

/// [`break_apart`], text included with `fonts`: text comes apart into one text per character, a
/// one-character text into its glyph's outline; a symbol instance into its first frame's contents;
/// a bitmap into a bitmap-filled shape.
pub fn break_apart_with(
    doc: &Document,
    frame: &FramePath,
    index: usize,
    fonts: Option<&ide_render::fonts::FontDb>,
) -> Result<Command, Error> {
    if let Some(r) = breakapart::break_apart(doc, frame, index, fonts) {
        return r;
    }
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut list = f.elements.clone().ok_or(Error::NoElement)?;
    match list.items.get(index) {
        Some(ide_model::Item::Typed(PageElement::Group(_))) => ungroup(doc, frame, index),
        Some(ide_model::Item::Typed(PageElement::Shape(s)))
            if s.is_drawing_object == Some(true) =>
        {
            let mut s = s.clone();
            s.is_drawing_object = None;
            s.selected = None;
            list.items.remove(index);
            Ok(Command::SetElements {
                frame: frame.clone(),
                elements: merged(list, &s),
            })
        }
        Some(ide_model::Item::Typed(PageElement::Primitive(p))) => {
            // Its outline as legacy 5.5 draws it, through its matrix, merged into the frame's
            // shape.
            let mut s = ide_geom::primitive::shape(p);
            if let Some(m) = p.matrix.as_ref().and_then(|w| w.get()) {
                transform_edges(&mut s, m.values());
            }
            list.items.remove(index);
            Ok(Command::SetElements {
                frame: frame.clone(),
                elements: merged(list, &s),
            })
        }
        _ => Err(Error::Unsupported),
    }
}

/// Modify ▸ Arrange.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    Front,
    Forward,
    Backward,
    Back,
}

/// Modify ▸ Arrange on the frame's elements `which` (indices), as legacy 5.5 does it. The selected
/// elements move as one block, keeping their order; the frame's raw shape stays at the bottom (it
/// can't be arranged, and nothing goes below it).
///
/// - Front / Back: the block to the top, or just above the raw shape.
/// - Forward: the block to just above the first element above it whose bounds overlap the
///   block's (passing those that don't); with none, nothing moves. Backward likewise
///   downwards.
///
/// `bounds` gives the bounds of the element at an index (left, top, right, bottom). Gives the command and the
/// moved elements' new indices; `None` when nothing moves.
pub fn arrange(
    doc: &Document,
    frame: &FramePath,
    which: &[usize],
    op: Arrange,
    bounds: impl Fn(usize) -> Option<(f64, f64, f64, f64)>,
) -> Result<Option<(Command, Vec<usize>)>, Error> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let list = f.elements.clone().ok_or(Error::NoElement)?;
    let raw = merge_shape(&list);
    let mut sel: Vec<usize> = which
        .iter()
        .copied()
        .filter(|&i| i < list.items.len() && Some(i) != raw)
        .collect();
    sel.sort_unstable();
    sel.dedup();
    let (Some(&lo), Some(&hi)) = (sel.first(), sel.last()) else {
        return Ok(None);
    };
    let floor = raw.map_or(0, |r| r + 1);
    let bound = bounds;
    let block_bounds =
        sel.iter()
            .filter_map(|&i| bound(i))
            .fold(None, |u: Option<(f64, f64, f64, f64)>, b| {
                Some(match u {
                    None => b,
                    Some((l, t, r, bo)) => (l.min(b.0), t.min(b.1), r.max(b.2), bo.max(b.3)),
                })
            });
    let overlaps = |i: usize| match (bound(i), block_bounds) {
        (Some(a), Some(b)) => a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3,
        _ => false,
    };
    let unselected = |i: &usize| !sel.contains(i);
    // Where the block goes: before which original element (an index into the list), or
    // at the end.
    let before: Option<usize> = match op {
        Arrange::Front => None,
        Arrange::Back => Some(floor).filter(|&i| i < list.items.len()),
        Arrange::Forward => {
            let Some(k) = (hi + 1..list.items.len())
                .filter(unselected)
                .find(|&k| overlaps(k))
            else {
                return Ok(None);
            };
            Some(k + 1).filter(|&i| i < list.items.len())
        }
        Arrange::Backward => {
            let Some(k) = (floor..lo).rev().filter(unselected).find(|&k| overlaps(k)) else {
                return Ok(None);
            };
            Some(k)
        }
    };
    let mut out = ide_model::List::new("elements");
    out.items = Vec::with_capacity(list.items.len());
    let block: Vec<_> = sel.iter().map(|&i| list.items[i].clone()).collect();
    let mut at = None;
    for (i, it) in list.items.iter().enumerate() {
        if Some(i) == before {
            at = Some(out.items.len());
            out.items.extend(block.iter().cloned());
        }
        if !sel.contains(&i) {
            out.items.push(it.clone());
        }
    }
    let at = at.unwrap_or_else(|| {
        let n = out.items.len();
        out.items.extend(block.iter().cloned());
        n
    });
    let moved: Vec<usize> = (at..at + block.len()).collect();
    let mut list = list;
    if out.items == list.items {
        return Ok(None);
    }
    list.items = out.items;
    Ok(Some((
        Command::SetElements {
            frame: frame.clone(),
            elements: Some(list),
        },
        moved,
    )))
}

/// Removes elements (indices into the frame's items) from a frame.
pub fn delete_elements(
    doc: &Document,
    frame: &FramePath,
    which: &[usize],
) -> Result<Command, Error> {
    let f = frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut list = f.elements.clone().ok_or(Error::NoElement)?;
    let mut k = 0;
    list.items.retain(|_| {
        k += 1;
        !which.contains(&(k - 1))
    });
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    })
}

/// The Paint Bucket at `(x, y)` (pixels) on the frame's merge shape; `None` when the point
/// is in no closed area.
pub fn paint_frame(
    doc: &Document,
    frame: &FramePath,
    at: (f64, f64),
    fill: &ide_geom::xfl::Paint,
) -> Result<Option<Command>, Error> {
    Ok(paint_frame_locked(doc, frame, at, fill, None, 0.0)?.map(|(c, _)| c))
}

/// The Paint Bucket's Gap Size modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GapSize {
    /// Don't Close Gaps.
    #[default]
    None,
    Small,
    Medium,
    Large,
}

impl GapSize {
    /// The gaps it closes are shorter than this many screen pixels (between the lines' ends, stroke
    /// widths aside; legacy 5.5).
    pub fn pixels(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Small => 2.0,
            Self::Medium => 6.0,
            Self::Large => 10.0,
        }
    }
}

/// A Paint Bucket edit and the matrix its gradient or bitmap fill got (frame pixels).
pub type Painted = (Command, Option<[f64; 6]>);

/// [`paint_frame`], a gradient or bitmap given the matrix `lock` (Lock Fill) rather than
/// fitted to the area. Also gives the matrix the fill got (what Lock Fill keeps). Gaps
/// shorter than `gap` frame pixels are closed (Gap Size: its pixels over the zoom).
pub fn paint_frame_locked(
    doc: &Document,
    frame: &FramePath,
    (x, y): (f64, f64),
    fill: &ide_geom::xfl::Paint,
    lock: Option<[f64; 6]>,
    gap: f64,
) -> Result<Option<Painted>, Error> {
    let (list, at, mut shape, old) = merge_state(doc, frame)?;
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let old = ide_geom::ops::close_gaps(&old, (x * k, y * k), gap * k);
    let area = ide_geom::ops::face_outline(&old, &old.faces(), (x * k, y * k));
    let f = ide_geom::xfl::fill_style_at(&mut shape, fill, &area, lock);
    let Some(result) = ide_geom::ops::paint(&old, (x * k, y * k), f) else {
        return Ok(None);
    };
    let used = lock.or_else(|| ide_geom::xfl::fill_matrix(fill, &area));
    Ok(Some((
        Command::SetElements {
            frame: frame.clone(),
            elements: with_shape(list, at, shape, &result),
        },
        used,
    )))
}

/// The element at `path`, for changing.
pub fn element_mut_pub<'a>(
    doc: &'a mut Document,
    path: &ElementPath,
) -> Option<&'a mut PageElement> {
    element_mut(doc, path).ok()
}

fn element_mut<'a>(
    doc: &'a mut Document,
    path: &ElementPath,
) -> Result<&'a mut PageElement, Error> {
    let tl: &mut Timeline = doc.timeline_mut(&path.timeline).ok_or(Error::NoTimeline)?;
    let layer = tl
        .layers
        .as_mut()
        .and_then(|l| l.iter_mut().nth(path.layer))
        .ok_or(Error::NoElement)?;
    let frame = layer
        .frames
        .as_mut()
        .and_then(|l| l.iter_mut().nth(path.keyframe))
        .ok_or(Error::NoElement)?;
    let mut list = frame.elements.as_mut().ok_or(Error::NoElement)?;
    let (last, groups) = path.element.split_last().ok_or(Error::NoElement)?;
    // Indices count every element of the list, including kinds kept as XML (as JSFL does).
    for &g in groups {
        match list.items.get_mut(g) {
            Some(ide_model::Item::Typed(PageElement::Group(grp))) => {
                list = grp.members.as_mut().ok_or(Error::NoElement)?;
            }
            _ => return Err(Error::NoElement),
        }
    }
    match list.items.get_mut(*last) {
        Some(ide_model::Item::Typed(e)) => Ok(e),
        Some(ide_model::Item::Other(_)) => Err(Error::Unsupported),
        None => Err(Error::NoElement),
    }
}

/// The element at `path` when the model keeps it as XML (component instances).
fn raw_element_mut<'a>(
    doc: &'a mut Document,
    path: &ElementPath,
) -> Option<&'a mut ide_xfl::xml::Element> {
    let tl = doc.timeline_mut(&path.timeline)?;
    let layer = tl.layers.as_mut()?.iter_mut().nth(path.layer)?;
    let frame = layer.frames.as_mut()?.iter_mut().nth(path.keyframe)?;
    let mut list = frame.elements.as_mut()?;
    let (last, groups) = path.element.split_last()?;
    for &g in groups {
        match list.items.get_mut(g)? {
            ide_model::Item::Typed(PageElement::Group(grp)) => list = grp.members.as_mut()?,
            _ => return None,
        }
    }
    match list.items.get_mut(*last)? {
        ide_model::Item::Other(ide_xfl::Node::Element(e)) => Some(e),
        _ => None,
    }
}

/// The matrix of an element kept as XML (`<matrix><Matrix …/></matrix>`).
fn raw_matrix(e: &ide_xfl::xml::Element) -> [f64; 6] {
    let m = e.child("matrix").and_then(|w| w.child("Matrix"));
    let get = |k: &str, d: f64| {
        m.and_then(|m| m.attr(k))
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    [
        get("a", 1.0),
        get("b", 0.0),
        get("c", 0.0),
        get("d", 1.0),
        get("tx", 0.0),
        get("ty", 0.0),
    ]
}

fn set_raw_matrix(e: &mut ide_xfl::xml::Element, v: [f64; 6]) {
    use ide_xfl::xml::{Element, Node};
    let [a, b, c, d, tx, ty] = v;
    let terms = [
        ("a", fixed(a), 1.0),
        ("b", fixed(b), 0.0),
        ("c", fixed(c), 0.0),
        ("d", fixed(d), 1.0),
        ("tx", twips(tx), 0.0),
        ("ty", twips(ty), 0.0),
    ];
    if e.child("matrix").is_none() {
        let mut w = Element::new("matrix");
        w.children.push(Node::Element(Element::new("Matrix")));
        e.children.insert(0, Node::Element(w));
    }
    for n in &mut e.children {
        let Node::Element(w) = n else { continue };
        if w.name != "matrix" {
            continue;
        }
        if w.child("Matrix").is_none() {
            w.children.push(Node::Element(Element::new("Matrix")));
        }
        for m in &mut w.children {
            let Node::Element(m) = m else { continue };
            if m.name != "Matrix" {
                continue;
            }
            for (k, val, ident) in terms {
                if val == ident {
                    m.attrs.retain(|(n, _)| n != k);
                } else {
                    m.set_attr(k, ide_model::xmlmap::format_number(val));
                }
            }
        }
    }
}

impl ElementPath {
    /// The first frame of its keyframe.
    pub fn first_frame(&self, doc: &Document) -> Option<u32> {
        let layer = doc
            .timeline(&self.timeline)?
            .layers
            .as_ref()?
            .iter()
            .nth(self.layer)?;
        let f = layer.frames.as_ref()?.iter().nth(self.keyframe)?;
        Some(f.index.unwrap_or(0))
    }
}

/// The element at `path`, for reading.
pub fn element<'a>(doc: &'a Document, path: &ElementPath) -> Option<&'a PageElement> {
    let tl = doc.timeline(&path.timeline)?;
    let layer = tl.layers.as_ref()?.iter().nth(path.layer)?;
    let frame = layer.frames.as_ref()?.iter().nth(path.keyframe)?;
    let mut list = frame.elements.as_ref()?;
    let (last, groups) = path.element.split_last()?;
    for &g in groups {
        match list.items.get(g)? {
            ide_model::Item::Typed(PageElement::Group(grp)) => list = grp.members.as_ref()?,
            _ => return None,
        }
    }
    match list.items.get(*last)? {
        ide_model::Item::Typed(e) => Some(e),
        ide_model::Item::Other(_) => None,
    }
}

/// An element's matrix (`a b c d tx ty`, translation in pixels), if its kind has one:
/// instances, text, bitmaps, primitives, and shapes that carry one.
pub fn element_matrix(e: &PageElement) -> Option<[f64; 6]> {
    let slot = match e {
        PageElement::SymbolInstance(i) => &i.matrix,
        PageElement::BitmapInstance(b) => &b.matrix,
        PageElement::Video(v) => &v.matrix,
        PageElement::Text(t) => &t.matrix,
        PageElement::Primitive(p) => &p.matrix,
        PageElement::Shape(s) if s.matrix.is_some() => &s.matrix,
        PageElement::Shape(_) | PageElement::Group(_) => return None,
    };
    Some(get_matrix(slot))
}

/// An element's matrix slot, if its kind has one.
fn matrix_slot(e: &mut PageElement) -> Option<&mut Option<Wrapped<Matrix>>> {
    match e {
        PageElement::SymbolInstance(i) => Some(&mut i.matrix),
        PageElement::BitmapInstance(b) => Some(&mut b.matrix),
        PageElement::Video(v) => Some(&mut v.matrix),
        PageElement::Text(t) => Some(&mut t.matrix),
        PageElement::Primitive(p) => Some(&mut p.matrix),
        // Shapes are positioned by their edges unless they already carry a matrix.
        PageElement::Shape(s) if s.matrix.is_some() => Some(&mut s.matrix),
        PageElement::Shape(_) | PageElement::Group(_) => None,
    }
}

fn get_matrix(slot: &Option<Wrapped<Matrix>>) -> [f64; 6] {
    slot.as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], Matrix::values)
}

pub fn set_matrix(slot: &mut Option<Wrapped<Matrix>>, v: [f64; 6]) {
    let [a, b, c, d, tx, ty] = v;
    let mut m = slot
        .as_ref()
        .and_then(|w| w.get())
        .cloned()
        .unwrap_or_default();
    // Legacy 5.5 omits identity terms.
    let keep = |x: f64, ident: f64| (x != ident).then_some(x);
    m.a = keep(fixed(a), 1.0);
    m.b = keep(fixed(b), 0.0);
    m.c = keep(fixed(c), 0.0);
    m.d = keep(fixed(d), 1.0);
    m.tx = keep(twips(tx), 0.0);
    m.ty = keep(twips(ty), 0.0);
    // Legacy 5.5 writes no matrix at all for the identity.
    if [m.a, m.b, m.c, m.d, m.tx, m.ty].iter().all(Option::is_none) {
        *slot = None;
        return;
    }
    match slot {
        Some(w) => match w.get_mut() {
            Some(old) => *old = m,
            None => *w = Wrapped::new("matrix", m),
        },
        None => *slot = Some(Wrapped::new("matrix", m)),
    }
}

/// Moves an element's content by `dx`, `dy` pixels.
fn translate(e: &mut PageElement, dx: f64, dy: f64) {
    if let PageElement::SymbolInstance(i) = e
        && i.matrix_3d.is_some()
    {
        three_d::transform(i, [1.0, 0.0, 0.0, 1.0, dx, dy]);
        return;
    }
    if let Some(slot) = matrix_slot(e) {
        let mut v = get_matrix(slot);
        v[4] += dx;
        v[5] += dy;
        set_matrix(slot, v);
        // A transformation point is stored in the parent's space for groups only.
        return;
    }
    match e {
        PageElement::Group(g) => {
            for m in g.members.iter_mut().flat_map(|l| l.iter_mut()) {
                translate(m, dx, dy);
            }
            if g.matrix.is_some() {
                let mut v = get_matrix(&g.matrix);
                v[4] += dx;
                v[5] += dy;
                set_matrix(&mut g.matrix, v);
            }
            if let Some(p) = g.transformation_point.as_mut().and_then(|w| w.get_mut()) {
                p.x = Some(twips(p.x.unwrap_or(0.0) + dx));
                p.y = Some(twips(p.y.unwrap_or(0.0) + dy));
            }
        }
        // A drawing object moves by its matrix, as legacy 5.5 saves it (draw.jsfl tc_*: an object
        // moved 30 px keeps its edges and gets `<Matrix tx="30">`).
        PageElement::Shape(s)
            if s.is_drawing_object == Some(true) || s.is_floating == Some(true) =>
        {
            let mut v = get_matrix(&s.matrix);
            v[4] = twips(v[4] + dx);
            v[5] = twips(v[5] + dy);
            set_matrix(&mut s.matrix, v);
        }
        PageElement::Shape(s) => {
            // Positioned by their edges; a kept transformation point is in the same
            // coordinates, so it moves too.
            if let Some(p) = s.transformation_point.as_mut().and_then(|w| w.get_mut()) {
                let nz = |v: f64| (v != 0.0).then_some(v);
                p.x = nz(twips(p.x.unwrap_or(0.0) + dx));
                p.y = nz(twips(p.y.unwrap_or(0.0) + dy));
            }
            use ide_xfl::edges::{self, Cmd, Coord, Point};
            let (ddx, ddy) = (Coord::from_twips(dx * 20.0), Coord::from_twips(dy * 20.0));
            // (At the ends of what a coordinate holds, 419 430 px, it stops.)
            let add = |a: Coord, b: Coord| Coord(a.0.saturating_add(b.0));
            let mv = |p: Point| Point::new(add(p.x, ddx), add(p.y, ddy));
            for edge in s.edges.iter_mut().flat_map(|l| l.iter_mut()) {
                edge.cubics = map_cubics(edge.cubics.take(), mv);
                let Some(Ok(cmds)) = edge.edges.as_deref().map(edges::parse) else {
                    continue;
                };
                let moved: Vec<Cmd> = cmds
                    .into_iter()
                    .map(|c| match c {
                        Cmd::Move(p) => Cmd::Move(mv(p)),
                        Cmd::Line(p) => Cmd::Line(mv(p)),
                        Cmd::Curve(c, p) => Cmd::Curve(mv(c), mv(p)),
                        other => other,
                    })
                    .collect();
                edge.edges = Some(edges::write(&moved));
            }
        }
        _ => {}
    }
}

/// `p` after `q` (both `a b c d tx ty`).
fn compose(p: [f64; 6], q: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, tx, ty] = p;
    let [qa, qb, qc, qd, qx, qy] = q;
    [
        a * qa + c * qb,
        b * qa + d * qb,
        a * qc + c * qd,
        b * qc + d * qd,
        a * qx + c * qy + tx,
        b * qx + d * qy + ty,
    ]
}

/// A stored matrix as legacy 5.5 holds it: scales and skews in 16.16.
fn held(m: [f64; 6]) -> [f64; 6] {
    let t = ide_model::geom::to_fixed;
    [t(m[0]), t(m[1]), t(m[2]), t(m[3]), m[4], m[5]]
}

/// Composes `by` into a matrix slot (creating it).
fn transform_slot(slot: &mut Option<Wrapped<Matrix>>, by: [f64; 6]) {
    let m = held(get_matrix(slot));
    set_matrix(slot, compose(by, m));
}

/// Transforms an element by `by`; `in_group` for group members (raw shapes there take a
/// matrix rather than having their edges moved).
pub(crate) fn transform(e: &mut PageElement, by: [f64; 6], in_group: bool) {
    match e {
        PageElement::Group(g) => {
            transform_slot(&mut g.matrix, by);
            for m in g.members.iter_mut().flat_map(|l| l.iter_mut()) {
                transform(m, by, true);
            }
            if let Some(p) = g.transformation_point.as_mut().and_then(|w| w.get_mut()) {
                let (x, y) = (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0));
                p.x = Some(twips(by[0] * x + by[2] * y + by[4]));
                p.y = Some(twips(by[1] * x + by[3] * y + by[5]));
            }
        }
        PageElement::Shape(s)
            if s.matrix.is_none()
                && s.is_drawing_object != Some(true)
                && s.is_floating != Some(true)
                && !in_group =>
        {
            transform_edges(s, by);
        }
        PageElement::SymbolInstance(i) if i.matrix_3d.is_some() => three_d::transform(i, by),
        other => {
            if let Some(slot) = matrix_slot_any(other) {
                transform_slot(slot, by);
            }
        }
    }
}

/// Every kind's matrix slot, raw shapes included.
fn matrix_slot_any(e: &mut PageElement) -> Option<&mut Option<Wrapped<Matrix>>> {
    match e {
        PageElement::Shape(s) => Some(&mut s.matrix),
        PageElement::Group(g) => Some(&mut g.matrix),
        other => matrix_slot(other),
    }
}

/// A gradient or bitmap fill's matrix slot.
fn fill_slot(f: &mut ide_model::style::Fill) -> Option<&mut Option<Wrapped<Matrix>>> {
    use ide_model::style::Fill;
    match f {
        Fill::Gradient(g) => Some(&mut g.matrix),
        Fill::Bitmap(bf) => Some(&mut bf.matrix),
        Fill::Solid(_) => None,
    }
}

/// A `cubics` attribute with every point mapped by `f` as the edges' points are (so the
/// records still match the moved edges); one that doesn't parse is dropped.
fn map_cubics(
    src: Option<String>,
    f: impl Fn(ide_xfl::edges::Point) -> ide_xfl::edges::Point,
) -> Option<String> {
    use ide_xfl::edges::Point;
    let recs = ide_xfl::cubics::parse(&src?).ok()?;
    let moved: Vec<_> = recs
        .iter()
        .map(|r| {
            r.map(|(x, y)| {
                let p = f(Point::new(x, y));
                (p.x, p.y)
            })
        })
        .collect();
    Some(ide_xfl::cubics::write(&moved))
}

/// Moves a raw shape's edge points and fill matrices through `by`; mirrored, its fills change
/// sides.
fn transform_edges(s: &mut ide_model::Shape, by: [f64; 6]) {
    use ide_xfl::edges::{self, Cmd, Coord, Point};
    let [a, b, c, d, tx, ty] = by;
    let map = |p: Point| {
        let (x, y) = (p.x.twips(), p.y.twips());
        Point::new(
            Coord::from_twips(a * x + c * y + tx * 20.0),
            Coord::from_twips(b * x + d * y + ty * 20.0),
        )
    };
    for edge in s.edges.iter_mut().flat_map(|l| l.iter_mut()) {
        if a * d - b * c < 0.0 {
            std::mem::swap(&mut edge.fill_style0, &mut edge.fill_style1);
        }
        edge.cubics = map_cubics(edge.cubics.take(), map);
        let Some(Ok(cmds)) = edge.edges.as_deref().map(edges::parse) else {
            continue;
        };
        let moved: Vec<Cmd> = cmds
            .into_iter()
            .map(|c| match c {
                Cmd::Move(p) => Cmd::Move(map(p)),
                Cmd::Line(p) => Cmd::Line(map(p)),
                Cmd::Curve(c, p) => Cmd::Curve(map(c), map(p)),
                other => other,
            })
            .collect();
        edge.edges = Some(edges::write(&moved));
    }
    for fs in s.fills.iter_mut().flat_map(|l| l.iter_mut()) {
        if let Some(slot) = fs.fill.as_mut().and_then(fill_slot) {
            transform_slot(slot, by);
        }
    }
    for ss in s.strokes.iter_mut().flat_map(|l| l.iter_mut()) {
        if let Some(slot) = ss
            .stroke
            .as_mut()
            .and_then(|st| st.fill.as_mut())
            .and_then(|w| w.get_mut())
            .and_then(fill_slot)
        {
            transform_slot(slot, by);
        }
    }
}

/// Applies `cmd` and returns its inverse.
pub fn apply(doc: &mut Document, cmd: &Command) -> Result<Command, Error> {
    Ok(match cmd {
        Command::Translate { path, dx, dy } => {
            if let Some(raw) = raw_element_mut(doc, path) {
                let mut v = raw_matrix(raw);
                v[4] += dx;
                v[5] += dy;
                set_raw_matrix(raw, v);
                return Ok(Command::Translate {
                    path: path.clone(),
                    dx: -dx,
                    dy: -dy,
                });
            }
            let e = element_mut(doc, path)?;
            // A 3D matrix is kept in rounded numbers: undone by putting the element back.
            if three_d::has(e) {
                let old = e.clone();
                translate(e, *dx, *dy);
                return Ok(Command::Replace {
                    path: path.clone(),
                    element: Box::new(old),
                });
            }
            translate(e, *dx, *dy);
            Command::Translate {
                path: path.clone(),
                dx: -dx,
                dy: -dy,
            }
        }
        Command::SetMatrix { path, matrix } => {
            if let Some(raw) = raw_element_mut(doc, path) {
                let old = raw_matrix(raw);
                set_raw_matrix(raw, *matrix);
                return Ok(Command::SetMatrix {
                    path: path.clone(),
                    matrix: old,
                });
            }
            let e = element_mut(doc, path)?;
            let slot = matrix_slot(e).ok_or(Error::NoMatrix)?;
            let old = get_matrix(slot);
            set_matrix(slot, *matrix);
            Command::SetMatrix {
                path: path.clone(),
                matrix: old,
            }
        }
        Command::Transform { path, by } => {
            if let Some(raw) = raw_element_mut(doc, path) {
                let old = raw_matrix(raw);
                set_raw_matrix(raw, compose(*by, held(old)));
                return Ok(Command::SetMatrix {
                    path: path.clone(),
                    matrix: old,
                });
            }
            let e = element_mut(doc, path)?;
            let old = e.clone();
            transform(e, *by, path.element.len() > 1);
            Command::Replace {
                path: path.clone(),
                element: Box::new(old),
            }
        }
        Command::Replace { path, element } => {
            let e = element_mut(doc, path)?;
            let old = std::mem::replace(e, (**element).clone());
            let (before, now) = (items_of([&old]), items_of([&**element]));
            let undo = Command::Replace {
                path: path.clone(),
                element: Box::new(old),
            };
            refuse_nested(doc, &path.timeline, &before, now, undo)?
        }
        Command::SetDocumentChild { name, child } => {
            let children = &mut doc.dom.extra.children;
            let at = children
                .iter()
                .position(|(_, n)| matches!(n, ide_xfl::xml::Node::Element(e) if e.name == *name));
            let old = at.map(|k| children.remove(k)).and_then(|(i, n)| match n {
                ide_xfl::xml::Node::Element(e) => Some((i, e)),
                _ => None,
            });
            if let Some((i, e)) = child {
                // Before any child at the same source position (a new child given the
                // position of the one it goes before).
                let at = children
                    .iter()
                    .position(|(k, _)| k >= i)
                    .unwrap_or(children.len());
                children.insert(at, (*i, ide_xfl::xml::Node::Element(e.clone())));
            }
            Command::SetDocumentChild {
                name: name.clone(),
                child: old,
            }
        }
        Command::SetLibrary { media, files } => {
            let old_media = std::mem::replace(&mut doc.dom.media, media.clone());
            let old_files = files
                .iter()
                .map(|(path, data)| {
                    let old = match data {
                        Some(d) => doc.other.files.insert(path.clone(), d.clone()),
                        None => doc.other.files.remove(path),
                    };
                    (path.clone(), old)
                })
                .collect();
            Command::SetLibrary {
                media: old_media,
                files: old_files,
            }
        }
        Command::SetGuides { timeline, guides } => {
            let tl = doc.timeline_mut(timeline).ok_or(Error::NoTimeline)?;
            let old = tl.guide_lines();
            tl.guides = ide_model::guides_attr(guides);
            Command::SetGuides {
                timeline: timeline.clone(),
                guides: old,
            }
        }
        Command::SetCurrentFrame { timeline, frame } => {
            let tl = doc.timeline_mut(timeline).ok_or(Error::NoTimeline)?;
            let old = std::mem::replace(&mut tl.current_frame, frame.filter(|&f| f > 0));
            Command::SetCurrentFrame {
                timeline: timeline.clone(),
                frame: old,
            }
        }
        Command::SetBindings { timeline, file } => {
            let tl = doc.timeline_mut(timeline).ok_or(Error::NoTimeline)?;
            let old_href = std::mem::replace(
                &mut tl.href_data_bindings_file,
                file.as_ref().map(|(n, _)| n.clone()),
            );
            let old = old_href.and_then(|h| {
                let key = format!("bin/{h}");
                // Another scene's too: it stays.
                let shared = (doc.scenes()).any(|t| t.href_data_bindings_file.as_ref() == Some(&h));
                let bytes = if shared {
                    doc.other.files.get(&key).cloned()?
                } else {
                    doc.other.files.remove(&key)?
                };
                Some((h, bytes))
            });
            if let Some((n, b)) = file {
                doc.other.files.insert(format!("bin/{n}"), b.clone());
            }
            Command::SetBindings {
                timeline: timeline.clone(),
                file: old,
            }
        }
        Command::SetLayers { timeline, layers } => {
            let tl = doc.timeline_mut(timeline).ok_or(Error::NoTimeline)?;
            let old = std::mem::replace(&mut tl.layers, layers.clone());
            let before = ide_model::nest::items_on(old.as_ref());
            let now = ide_model::nest::items_on(layers.as_ref());
            let undo = Command::SetLayers {
                timeline: timeline.clone(),
                layers: old,
            };
            refuse_nested(doc, timeline, &before, now, undo)?
        }
        Command::SetSymbols { includes, files } => {
            let old_includes = std::mem::replace(&mut doc.dom.symbols, includes.clone());
            let old_files = files
                .iter()
                .map(|(path, file)| {
                    let old = match file {
                        Some(f) => doc.symbols.insert(path.clone(), f.clone()),
                        None => doc.symbols.remove(path),
                    };
                    (path.clone(), old)
                })
                .collect();
            Command::SetSymbols {
                includes: old_includes,
                files: old_files,
            }
        }
        Command::SetFolders(f) => {
            Command::SetFolders(std::mem::replace(&mut doc.dom.folders, f.clone()))
        }
        Command::SetFonts(f) => Command::SetFonts(std::mem::replace(&mut doc.dom.fonts, f.clone())),
        Command::SetScenes(s) => Command::SetScenes(s.clone().put(doc)),
        Command::SetAccessibility(a) => Command::SetAccessibility(Box::new(a.put(doc))),
        Command::SetElements { frame, elements } => {
            let slot = list_mut(doc, frame)?;
            let old = std::mem::replace(slot, elements.clone());
            let before = items_of(old.iter().flat_map(ide_model::List::iter));
            let now = items_of(elements.iter().flat_map(ide_model::List::iter));
            let undo = Command::SetElements {
                frame: frame.clone(),
                elements: old,
            };
            refuse_nested(doc, &frame.timeline, &before, now, undo)?
        }
        Command::SetView(v) => {
            let old = ViewSettings::of(doc);
            let d = &mut doc.dom;
            d.grid_visible = v.grid_visible.then_some(true);
            d.grid_snap_to = v.grid_snap.then_some(true);
            d.grid_spacing_x = (v.grid_spacing.0 != 10.0).then_some(v.grid_spacing.0);
            d.grid_spacing_y = (v.grid_spacing.1 != 10.0).then_some(v.grid_spacing.1);
            d.grid_color = (!v.grid_color.eq_ignore_ascii_case("#949494"))
                .then(|| v.grid_color.to_ascii_uppercase());
            d.objects_snap_to = (!v.objects_snap).then_some(false);
            d.pixel_snap = v.pixel_snap.then_some(true);
            d.ruler_visible = v.rulers.then_some(true);
            d.guides_visible = (!v.guides_visible).then_some(false);
            d.guides_snap_to = (!v.guides_snap).then_some(false);
            d.guides_locked = v.guides_locked.then_some(true);
            d.guides_color = (!v.guides_color.eq_ignore_ascii_case(GUIDES_COLOR))
                .then(|| v.guides_color.to_ascii_uppercase());
            d.guides_snap_accuracy =
                (v.guides_accuracy != "Normal").then(|| v.guides_accuracy.clone());
            d.grid_snap_accuracy = (v.grid_accuracy != "Normal").then(|| v.grid_accuracy.clone());
            d.snap_align = (!v.snap_align).then_some(false);
            d.snap_align_horizontal_center = v.snap_align_center.0.then_some(true);
            d.snap_align_vertical_center = v.snap_align_center.1.then_some(true);
            d.snap_align_border_spacing =
                (v.snap_align_border != 0.0).then_some(v.snap_align_border);
            d.snap_align_horizontal_spacing =
                (v.snap_align_spacing.0 != 0.0).then_some(v.snap_align_spacing.0);
            d.snap_align_vertical_spacing =
                (v.snap_align_spacing.1 != 0.0).then_some(v.snap_align_spacing.1);
            Command::SetView(old)
        }
        Command::SetDocument(s) => {
            let d = &mut doc.dom;
            let old = DocumentSettings::of(d);
            // Legacy 5.5 omits defaults (550 × 400, 24 fps, white). The 3D perspective angle
            // follows the width ("Adjust 3D Perspective Angle to preserve current stage
            // projection", on by default).
            d.set_width_keeping_projection(s.width);
            d.height = (s.height != 400.0).then_some(s.height);
            d.frame_rate = (s.frame_rate != 24.0).then_some(s.frame_rate);
            d.background_color = (!s.background_color.eq_ignore_ascii_case("#FFFFFF"))
                .then(|| s.background_color.to_ascii_uppercase());
            d.ruler_unit_type = ide_model::document::RULER_UNITS
                .get(s.ruler_units)
                .and_then(|u| u.1)
                .map(str::to_owned);
            d.auto_save_enabled = s.auto_save.then_some(true);
            d.auto_save_interval_minutes =
                (s.auto_save_minutes != 10).then_some(s.auto_save_minutes);
            Command::SetDocument(old)
        }
        Command::SetPerspective { angle, vanishing } => {
            let d = &mut doc.dom;
            let old = Command::SetPerspective {
                angle: d.view_angle_3d.clone(),
                vanishing: (d.vanishing_point_3d_x, d.vanishing_point_3d_y),
            };
            d.view_angle_3d = angle.clone();
            (d.vanishing_point_3d_x, d.vanishing_point_3d_y) = *vanishing;
            old
        }
        Command::SetSharedLibraryUrl(u) => Command::SetSharedLibraryUrl(std::mem::replace(
            &mut doc.dom.shared_library_url,
            u.clone().filter(|u| !u.is_empty()),
        )),
        Command::SetPublishSettings(x) => Command::SetPublishSettings(
            std::mem::replace(&mut doc.publish_settings, x.as_deref().cloned()).map(Box::new),
        ),
        Command::SetLanguages(l) => {
            Command::SetLanguages(Box::new((**l).clone().put(&mut doc.dom)))
        }
        Command::ReplaceDocument(new) => Command::ReplaceDocument(WholeDocument(
            std::sync::Arc::new(std::mem::replace(doc, (*new.0).clone())),
        )),
        Command::Batch(cmds) => {
            let mut inverses = Vec::with_capacity(cmds.len());
            for c in cmds {
                match apply(doc, c) {
                    Ok(inv) => inverses.push(inv),
                    Err(e) => {
                        // Roll back what was done.
                        for inv in inverses.iter().rev() {
                            let _ = restore(doc, inv);
                        }
                        return Err(e);
                    }
                }
            }
            inverses.reverse();
            Command::Batch(inverses)
        }
    })
}

/// One History step.
#[derive(Debug, Clone)]
pub struct Step {
    pub label: String,
    pub command: Command,
    pub inverse: Command,
    /// The JSFL that does the same (History ▸ Copy Steps / Save As Command), if there is one.
    pub jsfl: Option<String>,
    /// Where the user was and what was selected before the step, for Undo, and after it, for Redo.
    pub before: Option<Place>,
    pub after: Option<Place>,
}

/// Where the user was: only the program that records it knows what is in it.
pub type Place = std::sync::Arc<dyn std::any::Any + Send + Sync>;

/// Done and undone steps (Edit ▸ Undo/Redo, the History panel). With Object-level Undo
/// ([`object_undo`]) these are the steps of the timeline [`History::focus`] last named, and
/// each other timeline's are kept aside.
#[derive(Debug, Default, Clone)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    object: Option<object_undo::Lists>,
    /// Steps gone from the front of `done` (more than Undo levels, Clear History): with them
    /// counted, a step's position stays the same ([`History::position`]).
    dropped: usize,
    /// Steps made since [`History::end_frame`].
    added: usize,
    /// The gesture that made the newest step.
    gesture: Option<u64>,
}

/// The JSFL of a step and of the same change going on: the later value, or both calls when
/// each changes things by an amount.
fn join_jsfl(a: Option<String>, b: Option<String>) -> Option<String> {
    // Half of it would not be the step.
    let (a, b) = (a?, b?);
    let by = [
        "By(",
        "scaleSelection(",
        "rotateSelection(",
        "skewSelection(",
        "3D",
    ];
    // The same call but for its last value: `set("x", 1)`, `set("x", 2)`.
    let stem = |t: &str| t.rfind([',', '(', '=']).map(|i| t[..i].to_owned());
    if by.iter().any(|w| b.contains(w)) || stem(&a) != stem(&b) {
        Some(format!("{a}\n{b}"))
    } else {
        Some(b)
    }
}

/// `a` then `b` as one command; just `b` where it replaces all that `a` set.
fn then(a: Command, b: Command) -> Command {
    let replaced = match (&a, &b) {
        (Command::Replace { path: p, .. }, Command::Replace { path: q, .. })
        | (Command::SetMatrix { path: p, .. }, Command::SetMatrix { path: q, .. }) => p == q,
        (Command::SetElements { frame: p, .. }, Command::SetElements { frame: q, .. }) => p == q,
        (Command::SetLayers { timeline: p, .. }, Command::SetLayers { timeline: q, .. }) => p == q,
        (Command::SetDocument(_), Command::SetDocument(_))
        | (Command::ReplaceDocument(_), Command::ReplaceDocument(_)) => true,
        _ => false,
    };
    if replaced {
        return b;
    }
    match a {
        Command::Batch(mut list) => {
            list.push(b);
            Command::Batch(list)
        }
        a => Command::Batch(vec![a, b]),
    }
}

impl History {
    /// Preferences ▸ Undo: Object-level Undo on or off. Switching forgets every step (as legacy
    /// 5.5's alert says); the document stays as it is.
    pub fn set_object_level(&mut self, on: bool) {
        if on != self.object_level() {
            self.clear();
            self.object = on.then(object_undo::Lists::default);
        }
    }

    pub fn object_level(&self) -> bool {
        self.object.is_some()
    }

    /// Object-level Undo: the lists of timeline `t` (the one being edited) become the ones
    /// Undo, Redo and the History panel use. Nothing with Document-level Undo.
    pub fn focus(&mut self, t: &TimelineRef) {
        let Some(o) = &mut self.object else {
            return;
        };
        if o.owner.as_ref() == Some(t) {
            return;
        }
        (self.added, self.gesture) = (0, None);
        let mine = (
            std::mem::take(&mut self.done),
            std::mem::take(&mut self.undone),
            std::mem::take(&mut self.dropped),
        );
        if let Some(owner) = o.owner.take()
            && mine.0.len() + mine.1.len() + mine.2 > 0
        {
            o.others.insert(owner, mine);
        }
        (self.done, self.undone, self.dropped) = o.others.remove(t).unwrap_or_default();
        o.owner = Some(t.clone());
    }

    /// Object-level Undo: after scenes moved or a symbol was renamed (not steps then), each
    /// list follows its timeline to where `to` says, and its steps point there too; a
    /// timeline gone takes its list with it.
    pub fn retarget(&mut self, to: &dyn Fn(&TimelineRef) -> Option<TimelineRef>) {
        let Some(o) = &mut self.object else {
            return;
        };
        object_undo::retarget_steps(&mut self.done, to);
        object_undo::retarget_steps(&mut self.undone, to);
        let gone = o.owner.as_ref().is_some_and(|t| to(t).is_none());
        o.owner = o.owner.as_ref().and_then(to);
        if gone {
            self.done.clear();
            self.undone.clear();
        }
        let others = std::mem::take(&mut o.others);
        for (t, (mut d, mut u, n0)) in others {
            if let Some(n) = to(&t) {
                object_undo::retarget_steps(&mut d, to);
                object_undo::retarget_steps(&mut u, to);
                o.others.insert(n, (d, u, n0));
            }
        }
    }

    /// Applies a command that isn't a step with Object-level Undo (a library, scene or
    /// document change); with Document-level Undo, a step as [`History::run`] makes.
    pub fn run_document(
        &mut self,
        doc: &mut Document,
        label: impl Into<String>,
        command: Command,
    ) -> Result<(), Error> {
        if self.object_level() {
            apply(doc, &command).map(|_| ())
        } else {
            self.run(doc, label, command)
        }
    }

    /// How many steps were made, also counting those dropped since: what to remember to find
    /// later the steps made after now. The length of `done` doesn't do, which stays the same
    /// once it is full.
    pub fn position(&self) -> usize {
        self.dropped + self.done.len()
    }

    /// Whether a step was made since [`History::end_frame`].
    pub fn fresh(&self) -> bool {
        self.added > 0
    }

    /// Where the user was before the newest step, if it isn't known yet.
    pub fn set_last_before(&mut self, place: Place) {
        if let Some(s) = self.done.last_mut() {
            s.before.get_or_insert(place);
        }
    }

    /// Where the user is after the newest step.
    pub fn set_last_after(&mut self, place: Place) {
        if let Some(s) = self.done.last_mut() {
            s.after = Some(place);
        }
    }

    /// Keeps at most `n` steps to undo (Preferences ▸ Undo levels), dropping the oldest.
    pub fn keep_last(&mut self, n: usize) {
        let n = n.max(1);
        if self.done.len() > n {
            let extra = self.done.len() - n;
            self.done.drain(..extra);
            self.dropped += extra;
        }
    }

    /// Applies a command as a new step (clearing redo).
    pub fn run(
        &mut self,
        doc: &mut Document,
        label: impl Into<String>,
        command: Command,
    ) -> Result<(), Error> {
        let inverse = apply(doc, &command)?;
        self.push(Step {
            label: label.into(),
            command,
            inverse,
            jsfl: None,
            before: None,
            after: None,
        });
        Ok(())
    }

    /// Adds a step already applied to the document (its `command` done, `inverse` undoing
    /// it), such as one JSFL call made on a copy of the document (clearing redo).
    pub fn push(&mut self, step: Step) {
        let step = if self.object_level() {
            object_undo::object_step(step)
        } else {
            step
        };
        self.done.push(step);
        self.undone.clear();
        self.added += 1;
    }

    /// After each frame of the program, with the gesture going on (a press of the mouse, a stay in
    /// a text field) if there is one: a step made in it joins the one it made before, so that a
    /// value dragged or typed is one step, as in legacy 5.5.
    pub fn end_frame(&mut self, gesture: Option<u64>) {
        let added = std::mem::take(&mut self.added);
        if added == 0 {
            return;
        }
        let same = gesture.is_some() && self.gesture == gesture;
        self.gesture = gesture;
        let n = self.done.len();
        if !same || added != 1 || n < 2 || self.done[n - 1].label != self.done[n - 2].label {
            return;
        }
        self.join_last();
    }

    /// The newest step made part of the one before, both of one gesture.
    pub fn join_last(&mut self) {
        if self.done.len() < 2 {
            return;
        }
        self.added = self.added.saturating_sub(1);
        if let (Some(b), Some(a)) = (self.done.pop(), self.done.pop()) {
            // The inverses the other way round: the later one first, so that the earlier
            // one's is all that is left where it replaces the same thing.
            self.done.push(Step {
                label: b.label,
                command: then(a.command, b.command),
                inverse: then(b.inverse, a.inverse),
                jsfl: join_jsfl(a.jsfl, b.jsfl),
                before: a.before,
                after: b.after,
            });
        }
    }

    /// Makes the newest `n` steps one step named `label` (undone and redone together), such
    /// as a file dropped on the stage: imported, then moved to where it dropped.
    pub fn merge_last(&mut self, n: usize, label: impl Into<String>) {
        // Those dropped meanwhile are gone.
        let n = n.min(self.done.len());
        if n < 2 {
            return;
        }
        self.added = self.added.saturating_sub(n - 1);
        let steps = self.done.split_off(self.done.len() - n);
        // With a part that has none, the rest would not be the step.
        let jsfl: Option<Vec<String>> = steps.iter().map(|s| s.jsfl.clone()).collect();
        let (mut cmds, mut invs) = (Vec::new(), Vec::new());
        let before = steps.first().and_then(|s| s.before.clone());
        let after = steps.last().and_then(|s| s.after.clone());
        for s in steps {
            cmds.push(s.command);
            invs.push(s.inverse);
        }
        invs.reverse();
        self.done.push(Step {
            label: label.into(),
            command: Command::Batch(cmds),
            inverse: Command::Batch(invs),
            jsfl: jsfl.map(|j| j.join("\n")),
            before,
            after,
        });
    }

    /// Another name for the newest step.
    pub fn relabel_last(&mut self, label: impl Into<String>) {
        if let Some(s) = self.done.last_mut() {
            s.label = label.into();
        }
    }

    /// Undoes the newest step and forgets it (nothing to redo): a step that turned out to
    /// change nothing, such as opening a drawing object left as it was.
    pub fn take_back(&mut self, doc: &mut Document) -> bool {
        let Some(step) = self.done.pop() else {
            return false;
        };
        self.added = self.added.saturating_sub(1);
        self.gesture = None;
        apply(doc, &step.inverse).is_ok()
    }

    /// Renames the newest step.
    pub fn rename_last(&mut self, label: impl Into<String>) {
        if let Some(s) = self.done.last_mut() {
            s.label = label.into();
        }
    }

    /// Records the JSFL equivalent of the newest step.
    pub fn set_last_jsfl(&mut self, jsfl: impl Into<String>) {
        if let Some(s) = self.done.last_mut() {
            s.jsfl = Some(jsfl.into());
        }
    }

    pub fn undo(&mut self, doc: &mut Document) -> Option<String> {
        let step = self.done.pop()?;
        (self.added, self.gesture) = (0, None);
        if !put_back(doc, &step.inverse, &step.command) {
            self.done.push(step);
            return None;
        }
        let label = step.label.clone();
        self.undone.push(step);
        Some(label)
    }

    pub fn redo(&mut self, doc: &mut Document) -> Option<String> {
        let step = self.undone.pop()?;
        (self.added, self.gesture) = (0, None);
        if !put_back(doc, &step.command, &step.inverse) {
            self.undone.push(step);
            return None;
        }
        let label = step.label.clone();
        self.done.push(step);
        Some(label)
    }

    /// History ▸ Clear History: forgets every step (the document stays as it is); with
    /// Object-level Undo, those of the timeline being edited.
    pub fn clear(&mut self) {
        self.dropped += self.done.len();
        self.done.clear();
        self.undone.clear();
    }

    /// Object-level Undo: the timeline whose steps these are.
    pub fn focused(&self) -> Option<&TimelineRef> {
        self.object.as_ref().and_then(|o| o.owner.as_ref())
    }

    pub fn done(&self) -> &[Step] {
        &self.done
    }

    pub fn undone(&self) -> &[Step] {
        &self.undone
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }
}

pub mod accessibility;
pub mod align;
pub mod behaviors;
mod breakapart;
pub mod builtin_presets;
pub mod char_ranges;
pub mod classic_motion;
pub mod code_edit;
pub mod color_effect;
pub mod compiled_clip;
pub mod component;
pub mod cue_points;
pub mod custom_ease;
pub mod databinding;
pub mod deco;
pub mod deco2;
pub mod deco_tool;
pub mod drawing_edit;
pub mod filters;
pub mod find;
pub mod flv_sound;
pub mod fonts;
pub mod frames;
pub mod ik;
pub mod ik_follow;
pub mod ik_shape;
mod ik_spring;
pub mod image_import;
pub mod layers;
pub mod library;
pub mod lifted;
pub mod magic_wand;
pub mod md5crypt;
pub mod morph;
mod morph_hints;
pub mod motion;
pub mod motion_as3;
pub mod motion_edit;
pub mod motion_path;
pub mod motion_props;
pub mod motion_span;
pub mod motion_xml;
pub mod object_undo;
pub mod persistent;
pub mod primitive;
pub mod publish_settings;
pub mod restyle;
pub mod scene;
pub mod script_text;
pub mod settle;
pub mod shape_hints;
pub mod snap;
pub mod sound;
pub mod source_path;
pub mod strings;
pub mod swatch_file;
pub mod swatches;
pub mod swc;
pub mod swc_as3;
pub mod swf_extract;
pub mod swf_history;
pub mod swf_import;
pub mod symbol;
pub mod take_apart;
pub mod text;
pub mod three_d;
pub mod to_bitmap;
pub mod trace_bitmap;
pub mod transform;
pub mod ttf_write;
pub mod tween_filters;
pub mod unstepped;
pub mod video_import;
pub mod view_defaults;

#[cfg(test)]
pub(crate) mod tests_support {
    /// `DOMDocument.xml` as the document would save it.
    pub fn dom_bytes(d: &ide_model::Document) -> Vec<u8> {
        d.save().get("DOMDocument.xml").unwrap().to_vec()
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod history_limit_tests {
    use super::*;

    /// Preferences ▸ Undo levels: only the last `n` steps can be undone.
    #[test]
    fn keep_last_drops_the_oldest_steps() {
        let mut doc = Document::new_blank("t");
        let mut h = History::default();
        for k in 0..5 {
            let c = Command::SetDocument(DocumentSettings {
                width: 100.0 + f64::from(k),
                ..DocumentSettings::of(&doc.dom)
            });
            h.run(&mut doc, format!("s{k}"), c).unwrap();
        }
        h.keep_last(2);
        let labels: Vec<&str> = h.done().iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["s3", "s4"]);
    }
}
