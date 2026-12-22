//! The stage's right-click menus, as legacy 5.5 shows them (its menu resources): one per kind of
//! selection. Every entry runs the main menu's command for it (and is ticked or greyed as that is);
//! an entry SplashCraft has no command for is shown greyed, as legacy 5.5 greys what doesn't apply.

use ide_model::PageElement;

/// What the right-click is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Empty stage.
    Stage,
    /// A raw shape.
    Shape,
    /// A drawing object or a primitive.
    Object,
    Group,
    /// A movie clip, button or graphic instance.
    Symbol,
    /// An ActionScript 3.0 FLVPlayback instance (menu 79): the video items, then a symbol's.
    VideoComponent,
    StaticText,
    /// Dynamic or input text.
    FieldText,
    Bitmap,
    Video,
    /// Several things.
    Several,
}

impl Kind {
    pub fn of(selected: &[&PageElement]) -> Kind {
        match selected {
            [] => Kind::Stage,
            [e] => match e {
                PageElement::Shape(s) if s.is_drawing_object == Some(true) => Kind::Object,
                PageElement::Shape(_) => Kind::Shape,
                PageElement::Primitive(_) => Kind::Object,
                PageElement::Group(_) => Kind::Group,
                PageElement::SymbolInstance(_) => Kind::Symbol,
                PageElement::Text(t) if t.kind == "DOMStaticText" => Kind::StaticText,
                PageElement::Text(_) => Kind::FieldText,
                PageElement::BitmapInstance(_) => Kind::Bitmap,
                PageElement::Video(_) => Kind::Video,
            },
            // Texts and groups keep their own menu when several of them are selected, symbols and
            // mixed kinds don't (menu 185).
            [first, rest @ ..] => match Kind::of(&[first]) {
                k @ (Kind::StaticText | Kind::FieldText | Kind::Group)
                    if rest.iter().all(|e| Kind::of(&[e]) == k) =>
                {
                    k
                }
                _ => Kind::Several,
            },
        }
    }
}

/// One line of a menu.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// Its label and the main menu's (menu, item) it runs; `None`: shown greyed.
    Item(&'static str, Option<(&'static str, &'static str)>),
    Sep,
    Sub(&'static str, Vec<Entry>),
    /// Something with no main-menu item of its own.
    Act(&'static str, Act),
}

/// The stage menu's own actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    ShowInLibrary,
    /// Edit in New Window (a symbol instance's).
    EditInNewWindow,
    /// Edit with… (a bitmap instance's library bitmap, as the Library's Edit with…).
    EditWith,
    /// Edit, shown as "Edit with <application>": the bitmap's source file opened with the system's
    /// application for it.
    EditSource,
    /// Set (`true`) and Reset Transformation Point: the 3D tools' centre point.
    CentrePoint3D(bool),
    /// The timeline's motion commands, on the clicked element's layer at the current frame.
    CopyMotion,
    CopyMotionAs3,
    SaveMotionPreset,
    ReversePath,
    Roving(bool),
    /// Text: Scrollable (ticked when it scrolls), Check Spelling, Find Next / Previous Link.
    Scrollable,
    CheckSpelling,
    FindLink(bool),
    /// Swap Video…: Swap Bitmap's dialog, listing the library's videos.
    SwapVideo,
    /// An FLVPlayback's Play, Pause, Rewind, Add Cue Point, Preview, Set Source, Export Frame.
    Video(crate::flv_stage::VideoAct),
}

use Entry::{Act as Do, Item, Sep, Sub};

#[allow(non_upper_case_globals)]
const ShowInLibrary: Entry = Do("Show in Library", Act::ShowInLibrary);

fn arrange() -> Entry {
    Sub(
        "Arrange",
        vec![
            Item(
                "Bring to Front",
                Some(("Modify", "Arrange ▸ Bring to Front")),
            ),
            Item("Bring Forward", Some(("Modify", "Arrange ▸ Bring Forward"))),
            Item("Send Backward", Some(("Modify", "Arrange ▸ Send Backward"))),
            Item("Send to Back", Some(("Modify", "Arrange ▸ Send to Back"))),
            Sep,
            Item("Lock", Some(("Modify", "Arrange ▸ Lock"))),
            Item("Unlock All", Some(("Modify", "Arrange ▸ Unlock All"))),
        ],
    )
}

fn motion_path() -> Entry {
    Sub(
        "Motion Path",
        vec![
            Do("Switch keyframes to roving", Act::Roving(true)),
            Do("Switch keyframes to non-roving", Act::Roving(false)),
            Sep,
            Do("Reverse Path", Act::ReversePath),
        ],
    )
}

/// The top of most menus: tweens, the clipboard, motion, selection.
fn head(shape_tween: bool, preset: bool) -> Vec<Entry> {
    let mut v = vec![Item(
        "Create Motion Tween",
        Some(("Insert", "Motion Tween")),
    )];
    if shape_tween {
        v.push(Item("Create Shape Tween", Some(("Insert", "Shape Tween"))));
    }
    v.extend([
        Sep,
        Item("Cut", Some(("Edit", "Cut"))),
        Item("Copy", Some(("Edit", "Copy"))),
        Item("Paste", Some(("Edit", "Paste in Center"))),
        Sep,
        Do("Copy Motion", Act::CopyMotion),
        Do("Copy Motion as ActionScript 3.0...", Act::CopyMotionAs3),
        Item("Paste Motion", Some(("Edit", "Timeline ▸ Paste Motion"))),
        Item(
            "Paste Motion Special...",
            Some(("Edit", "Timeline ▸ Paste Motion Special…")),
        ),
    ]);
    if preset {
        v.push(Do("Save as Motion Preset...", Act::SaveMotionPreset));
    }
    v.extend([
        Sep,
        Item("Select All", Some(("Edit", "Select All"))),
        Item("Deselect All", Some(("Edit", "Deselect All"))),
        Sep,
        Item(
            "Free Transform",
            Some(("Modify", "Transform ▸ Free Transform")),
        ),
    ]);
    v
}

fn convert() -> [Entry; 2] {
    [
        Item(
            "Convert to Symbol...",
            Some(("Modify", "Convert to Symbol…")),
        ),
        Item("Convert to Bitmap", Some(("Modify", "Convert to Bitmap"))),
    ]
}

/// The menu for `kind`. Whether Create Shape Tween applies to the selection is legacy 5.5's greying
/// (shapes, drawing objects and primitives only).
pub fn menu(kind: Kind) -> Vec<Entry> {
    let break_apart = || {
        [
            Item("Break Apart", Some(("Modify", "Break Apart"))),
            Item(
                "Distribute to Layers",
                Some(("Modify", "Timeline ▸ Distribute to Layers")),
            ),
        ]
    };
    let mut v = Vec::new();
    match kind {
        Kind::Stage => {
            v.extend([
                Item("Cut", Some(("Edit", "Cut"))),
                Item("Copy", Some(("Edit", "Copy"))),
                Item("Paste", Some(("Edit", "Paste in Center"))),
                Item("Paste in Place", Some(("Edit", "Paste in Place"))),
                Sep,
                Item("Select All", Some(("Edit", "Select All"))),
                Item("Deselect All", Some(("Edit", "Deselect All"))),
                Sep,
                Item("Rulers", Some(("View", "Rulers"))),
                Sub(
                    "Grid",
                    vec![
                        Item("Show Grid", Some(("View", "Grid ▸ Show Grid"))),
                        Item("Edit Grid...", Some(("View", "Grid ▸ Edit Grid…"))),
                    ],
                ),
                Sub(
                    "Guides",
                    vec![
                        Item("Show Guides", Some(("View", "Guides ▸ Show Guides"))),
                        Item("Lock Guides", Some(("View", "Guides ▸ Lock Guides"))),
                        Sep,
                        Item("Edit Guides...", Some(("View", "Guides ▸ Edit Guides…"))),
                        Item("Clear Guides", Some(("View", "Guides ▸ Clear Guides"))),
                    ],
                ),
                Sub(
                    "Snapping",
                    vec![
                        Item("Snap Align", Some(("View", "Snapping ▸ Snap Align"))),
                        Item("Snap to Grid", Some(("View", "Snapping ▸ Snap to Grid"))),
                        Item(
                            "Snap to Guides",
                            Some(("View", "Snapping ▸ Snap to Guides")),
                        ),
                        Item(
                            "Snap to Pixels",
                            Some(("View", "Snapping ▸ Snap to Pixels")),
                        ),
                        Item(
                            "Snap to Objects",
                            Some(("View", "Snapping ▸ Snap to Objects")),
                        ),
                        Sep,
                        Item(
                            "Edit Snapping...",
                            Some(("View", "Snapping ▸ Edit Snapping…")),
                        ),
                    ],
                ),
                Sep,
                Item("Document Properties...", Some(("Modify", "Document…"))),
                Item("File Info...", Some(("File", "File Info…"))),
            ]);
        }
        Kind::Shape => {
            v.extend(head(true, true));
            v.extend([
                Item("Distort", Some(("Modify", "Transform ▸ Distort"))),
                Item("Envelope", Some(("Modify", "Transform ▸ Envelope"))),
                Sep,
                Item(
                    "Distribute to Layers",
                    Some(("Modify", "Timeline ▸ Distribute to Layers")),
                ),
                Sep,
                motion_path(),
                Sep,
            ]);
            v.extend(convert());
        }
        Kind::Object | Kind::Several => {
            v.extend(head(true, false));
            v.extend([arrange(), Sep]);
            v.extend(break_apart());
            v.extend([Sep, motion_path(), Sep]);
            v.extend(convert());
        }
        Kind::Group => {
            v.extend(head(true, false));
            v.extend([arrange(), Sep]);
            v.extend(break_apart());
            v.extend([
                Sep,
                Item("Edit Selected", Some(("Edit", "Edit Selected"))),
                Sep,
                motion_path(),
                Sep,
            ]);
            v.extend(convert());
        }
        Kind::Symbol | Kind::VideoComponent => {
            if kind == Kind::VideoComponent {
                use crate::flv_stage::VideoAct as V;
                v.extend([
                    Do("Play", Act::Video(V::Play)),
                    Do("Pause", Act::Video(V::Pause)),
                    Do("Rewind", Act::Video(V::Rewind)),
                    Do("Add Cue Point", Act::Video(V::AddCuePoint)),
                    Do("Preview", Act::Video(V::Preview)),
                    Sep,
                    Do("Set Source", Act::Video(V::SetSource)),
                    Sep,
                    Do("Export Frame", Act::Video(V::ExportFrame)),
                    Sep,
                ]);
            }
            v.extend(head(true, true));
            v.extend([arrange(), Sep]);
            v.extend(break_apart());
            v.extend([
                Sep,
                motion_path(),
                Sep,
                Item("Edit", Some(("Edit", "Edit Selected"))),
                Item("Edit in Place", Some(("Edit", "Edit in Place"))),
                Do("Edit in New Window", Act::EditInNewWindow),
                Sep,
                Item("Actions", Some(("Window", "Actions"))),
                Sep,
                Item("Swap Symbol...", Some(("Modify", "Symbol ▸ Swap Symbol…"))),
                Item(
                    "Duplicate Symbol...",
                    Some(("Modify", "Symbol ▸ Duplicate Symbol…")),
                ),
                Do("Set Transformation Point", Act::CentrePoint3D(true)),
                Do("Reset Transformation Point", Act::CentrePoint3D(false)),
            ]);
            v.extend(convert());
            v.extend([Sep, ShowInLibrary]);
        }
        Kind::StaticText => {
            v.extend(head(true, true));
            v.extend([arrange(), Sep]);
            v.extend(break_apart());
            v.extend([Sep, Item("Edit", None), Sep, motion_path(), Sep]);
            v.extend(convert());
            v.extend([Sep, Do("Check Spelling...", Act::CheckSpelling)]);
        }
        Kind::FieldText => {
            v.extend([
                Item("Create Motion Tween", Some(("Insert", "Motion Tween"))),
                Sep,
                Do("Find Previous Link", Act::FindLink(false)),
                Do("Find Next Link", Act::FindLink(true)),
                Sep,
                Item("Cut", Some(("Edit", "Cut"))),
                Item("Copy", Some(("Edit", "Copy"))),
                Item("Paste", Some(("Edit", "Paste in Center"))),
                Sep,
                Item("Select All", Some(("Edit", "Select All"))),
                Item("Deselect All", Some(("Edit", "Deselect All"))),
                Sep,
                Item(
                    "Free Transform",
                    Some(("Modify", "Transform ▸ Free Transform")),
                ),
                arrange(),
                Sep,
            ]);
            v.extend(break_apart());
            v.extend([
                Sep,
                Do("Scrollable", Act::Scrollable),
                Do("Check Spelling...", Act::CheckSpelling),
                Sep,
                motion_path(),
                Sep,
            ]);
            v.extend(convert());
        }
        Kind::Bitmap | Kind::Video => {
            v.extend(head(false, kind == Kind::Video));
            v.extend([arrange(), Sep]);
            if kind == Kind::Bitmap {
                v.extend(break_apart());
                v.extend([
                    Sep,
                    Do("Edit", Act::EditSource),
                    Do("Edit with...", Act::EditWith),
                    Item("Swap Bitmap...", Some(("Modify", "Bitmap ▸ Swap Bitmap…"))),
                ]);
            } else {
                v.extend([
                    Item(
                        "Distribute to Layers",
                        Some(("Modify", "Timeline ▸ Distribute to Layers")),
                    ),
                    Sep,
                    Do("Swap Video ...", Act::SwapVideo),
                ]);
            }
            v.extend([Sep, motion_path(), Sep]);
            v.extend(convert());
            v.extend([Sep, ShowInLibrary]);
        }
    }
    v
}

/// Whether Create Shape Tween is greyed for `kind` (legacy 5.5 offers it for shapes, drawing
/// objects and primitives).
pub fn shape_tween_greyed(kind: Kind) -> bool {
    !matches!(kind, Kind::Shape | Kind::Object)
}
