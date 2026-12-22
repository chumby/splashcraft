//! The Movie Explorer (Window ▸ Movie Explorer, Alt+F3), as legacy 5.5 has it: the document's
//! scenes and symbol definitions as a tree of layers, frames, instances, text, frame scripts,
//! sounds and bitmaps, filtered by the Show buttons and Find.

use crate::modal::DialogButton as _;
use crate::session::Session;
use ide_model::{Document, PageElement, Timeline, TimelineRef};

/// Where a tree row leads.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A keyframe's element (top level) at frame `frame`.
    Element {
        timeline: TimelineRef,
        layer: usize,
        keyframe: usize,
        element: usize,
        frame: u32,
    },
    /// A frame (its script or sound), on a layer when it is known.
    Frame {
        timeline: TimelineRef,
        layer: Option<usize>,
        frame: u32,
    },
    /// A symbol definition.
    Symbol(String),
    Scene(usize),
}

/// What the Movie Explorer asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum ExplorerAct {
    /// Go to Location: show the timeline and frame, select the element.
    Go(Target),
    /// Rows clicked, the last one last: to its scene or symbol, staying in the current frame, with
    /// what the rows stand for there selected.
    Pick(Vec<Target>),
    /// A script's row double-clicked: go there and show the Actions panel.
    Script(Target),
    /// Rename on a text field's row: its text.
    SetText(Target, String),
    /// Go to Symbol Definition / double-click a symbol.
    EditSymbol(String),
    /// Select Symbol Instances: the symbol's instances in the current frame.
    SelectInstances(String),
    /// Show in Library.
    FindInLibrary(String),
    /// Edit in Place: the element's symbol, in place.
    EditInPlace(Target),
    /// Cut, Copy, Paste or Clear on the rows' elements (selected there first).
    Edit(Vec<Target>, EditOp),
    /// Rename: library symbol `.0` named `.1` (its short name).
    Rename(String, String),
    /// Edit in New Window: the symbol in a new window (tab) on the document.
    EditInNewWindow(String),
    /// Rename on a scene row: scene `.0` named `.1`.
    RenameScene(usize, String),
}

/// What Rename is renaming.
#[derive(Debug, Clone, PartialEq)]
enum Renaming {
    Symbol(String),
    Scene(usize),
    Text(Target),
}

/// The first instance of symbol `name` on scene `scene`'s timeline (layers top first, then
/// keyframes, then stacking order), as the explorer's target for it.
pub(crate) fn first_instance(
    doc: &ide_model::Document,
    scene: usize,
    name: &str,
) -> Option<Target> {
    let tl = doc.scenes().nth(scene)?;
    for (li, layer) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
        for (ki, f) in layer.frames.iter().flat_map(|l| l.iter()).enumerate() {
            for (ei, e) in f.elements.iter().flat_map(|l| l.iter()).enumerate() {
                if let PageElement::SymbolInstance(i) = e
                    && i.library_item_name.as_deref() == Some(name)
                {
                    return Some(Target::Element {
                        timeline: TimelineRef::Scene(scene),
                        layer: li,
                        keyframe: ki,
                        element: ei,
                        frame: f.index.unwrap_or(0),
                    });
                }
            }
        }
    }
    None
}

/// The Movie Explorer's Cut, Copy, Paste and Clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditOp {
    Cut,
    Copy,
    Paste,
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Document,
    Scene,
    Layer,
    Frame,
    Instance,
    Text,
    Script,
    Sound,
    Bitmap,
    Video,
    Symbol,
    Definitions,
    Line,
}

#[derive(Debug, Clone)]
struct Node {
    label: String,
    kind: Kind,
    target: Option<Target>,
    /// The library item it names (instances, bitmaps, symbol definitions).
    item: Option<String>,
    /// A text field's text.
    text: Option<String>,
    /// Where it is, as the line under the tree shows it once clicked.
    path: String,
    children: Vec<Node>,
}

/// A row clicked: its place in the tree and what it stands for.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    id: String,
    target: Option<Target>,
    item: Option<String>,
    text: Option<String>,
    path: String,
    kind: Kind,
}

impl Row {
    fn new(id: &str, n: &Node) -> Self {
        Self {
            id: id.to_owned(),
            target: n.target.clone(),
            item: n.item.clone(),
            text: n.text.clone(),
            path: n.path.clone(),
            kind: n.kind,
        }
    }
}

/// How a row was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Click {
    Alone,
    /// With Shift: every row from the last one clicked alone.
    Range,
    /// With Command (Ctrl): in or out of those selected.
    Toggle,
}

/// The lines of a script, as rows (blank ones left out) leading where the script does.
fn script_lines(code: &str, target: &Target, path: &str) -> Vec<Node> {
    code.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut n = Node::new(l.trim(), Kind::Line);
            n.target = Some(target.clone());
            path.clone_into(&mut n.path);
            n
        })
        .collect()
}

impl Node {
    fn new(label: impl Into<String>, kind: Kind) -> Self {
        Self {
            label: label.into(),
            kind,
            target: None,
            item: None,
            text: None,
            path: String::new(),
            children: Vec::new(),
        }
    }
}

/// An element to select in the tree: timeline, layer, keyframe, top-level element.
pub type Reveal = (TimelineRef, usize, usize, usize);

fn reveal_id() -> egui::Id {
    egui::Id::new("movie-explorer reveal")
}

/// Asks the Movie Explorer to select `r` and open the branches above it, the next time it
/// is drawn (Check Spelling with Setup's "Show in Movie Explorer panel").
pub fn request_reveal(ctx: &egui::Context, r: Reveal) {
    ctx.data_mut(|d| d.insert_temp(reveal_id(), r));
}

/// The Show buttons and panel menu toggles.
#[derive(Debug)]
pub struct MovieExplorer {
    /// What the tree shows: legacy 5.5's Movie Explorer Settings.
    /// The Show buttons set them in groups.
    pub show_text: bool,
    pub show_buttons: bool,
    pub show_movie_clips: bool,
    pub show_graphics: bool,
    pub show_scripts: bool,
    pub show_video: bool,
    pub show_bitmaps: bool,
    pub show_sounds: bool,
    pub show_layers: bool,
    pub show_frames: bool,
    pub movie_elements: bool,
    pub symbol_definitions: bool,
    pub all_scenes: bool,
    pub find: String,
    /// The rows selected, the one clicked last at the end.
    selected: Vec<Row>,
    /// The row a Shift-click reaches from (its place in the tree).
    anchor: String,
    /// The rows as drawn, top down, and a click on one, taken up once all are.
    drawn: Vec<Row>,
    click: Option<(usize, Click)>,
    /// Rename: what, and the name typed, in the row `rename_row`.
    renaming: Option<(Renaming, String)>,
    rename_row: String,
    /// Rename has just started: focus its field with the name selected, as legacy 5.5's.
    rename_focus: bool,
    /// Movie Explorer Settings, open: its ticks until OK.
    settings: Option<Settings>,
}

/// Movie Explorer Settings' ticks: Show (Text, Buttons, Movie clips, Video, ActionScript,
/// Bitmaps, Graphics, Sounds, Layers, Frames) and Context (Movie elements, Symbol
/// definitions), in the dialog's order.
type Settings = [bool; 12];

const SETTINGS_LABELS: [&str; 12] = [
    "Text",
    "Buttons",
    "Movie clips",
    "Video",
    "ActionScript",
    "Bitmaps",
    "Graphics",
    "Sounds",
    "Layers",
    "Frames",
    "Movie elements",
    "Symbol definitions",
];

/// The collapsing state's id of the tree's node at `path`.
fn node_id(path: &[usize]) -> egui::Id {
    egui::Id::new(("movie-explorer", path.to_vec()))
}

/// The paths of the tree's nodes that have children, depth first.
fn branches(n: &Node, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    if !n.children.is_empty() {
        out.push(path.clone());
    }
    for (i, c) in n.children.iter().enumerate() {
        path.push(i);
        branches(c, path, out);
        path.pop();
    }
}

impl Default for MovieExplorer {
    fn default() -> Self {
        Self {
            show_text: true,
            show_buttons: true,
            show_movie_clips: true,
            show_graphics: true,
            show_scripts: true,
            show_video: true,
            show_bitmaps: true,
            show_sounds: true,
            show_layers: false,
            show_frames: false,
            movie_elements: true,
            // Legacy 5.5's settings: movie elements only, the current scene.
            symbol_definitions: false,
            all_scenes: false,
            find: String::new(),
            selected: Vec::new(),
            anchor: String::new(),
            drawn: Vec::new(),
            click: None,
            renaming: None,
            rename_row: String::new(),
            rename_focus: false,
            settings: None,
        }
    }
}

fn text_of(t: &ide_model::element::Text) -> (String, String) {
    let chars = ide_command::text::chars(t);
    let s: String = chars.iter().map(|(c, _)| *c).collect();
    let font = chars
        .first()
        .map(|(_, a)| {
            format!(
                "({}, {} pts)",
                a.face.as_deref().unwrap_or("Times New Roman"),
                a.size.unwrap_or(12.0)
            )
        })
        .unwrap_or_default();
    (s, font)
}

impl MovieExplorer {
    /// The settings' flags, in [`SETTINGS_LABELS`]' order.
    fn flags(&mut self) -> [&mut bool; 12] {
        [
            &mut self.show_text,
            &mut self.show_buttons,
            &mut self.show_movie_clips,
            &mut self.show_video,
            &mut self.show_scripts,
            &mut self.show_bitmaps,
            &mut self.show_graphics,
            &mut self.show_sounds,
            &mut self.show_layers,
            &mut self.show_frames,
            &mut self.movie_elements,
            &mut self.symbol_definitions,
        ]
    }

    fn settings_now(&mut self) -> Settings {
        self.flags().map(|f| *f)
    }

    fn apply_settings(&mut self, v: Settings) {
        for (f, v) in self.flags().into_iter().zip(v) {
            *f = v;
        }
    }

    /// Whether an instance of a symbol of `symbol_type` ("button", "graphic", else a movie
    /// clip) is shown.
    fn shows_instance(&self, symbol_type: Option<&str>) -> bool {
        match symbol_type {
            Some("button") => self.show_buttons,
            Some("graphic") => self.show_graphics,
            _ => self.show_movie_clips,
        }
    }

    /// The rows for one element (and what is inside a group).
    /// `at`: the path of the frame they are in.
    fn element_nodes(&self, e: &PageElement, target: &Target, at: &str, out: &mut Vec<Node>) {
        let mut push = |mut n: Node, item: Option<String>| {
            n.target = Some(target.clone());
            let name = n.text.as_ref().or(item.as_ref()).unwrap_or(&n.label);
            n.path = format!("{at} -> {name}");
            n.item = item;
            out.push(n);
        };
        match e {
            PageElement::SymbolInstance(i) if self.shows_instance(i.symbol_type.as_deref()) => {
                let item = i.library_item_name.clone().unwrap_or_default();
                let label = match i.name.as_deref() {
                    // Legacy 5.5's "Clip, ‹c1›".
                    Some(n) if !n.is_empty() => format!("{item}, ‹{n}›"),
                    // Unnamed: the symbol's name (legacy 5.5's "Ball").
                    _ => item.clone(),
                };
                let mut n = Node::new(label, Kind::Instance);
                if self.show_scripts
                    && let Some(a) = &i.actionscript
                {
                    let code: String = a.text();
                    let mut s = Node::new(
                        format!("Actions for {}", i.name.as_deref().unwrap_or(&item)),
                        Kind::Script,
                    );
                    s.target = Some(target.clone());
                    s.path = format!("{at} -> {item}");
                    s.children = script_lines(&code, target, &s.path);
                    n.children.push(s);
                }
                push(n, Some(item));
            }
            PageElement::Text(t) if self.show_text => {
                let (s, font) = text_of(t);
                let s = s.replace(['\r', '\n'], " ");
                // Legacy 5.5's "xyz, ‹field1›, (ArialMT, 12 pts)".
                let mut parts = vec![if s.is_empty() {
                    "(empty)".to_owned()
                } else {
                    s.clone()
                }];
                if let Some(n) = t.name.as_deref().filter(|n| !n.is_empty()) {
                    parts.push(format!("‹{n}›"));
                }
                if !font.is_empty() {
                    parts.push(font);
                }
                let mut n = Node::new(parts.join(", "), Kind::Text);
                n.text = Some(s);
                push(n, None);
            }
            PageElement::BitmapInstance(b) if self.show_bitmaps => {
                let item = b.library_item_name.clone().unwrap_or_default();
                push(Node::new(format!("<{item}>"), Kind::Bitmap), Some(item));
            }
            PageElement::Video(v) if self.show_video => {
                let item = v.library_item_name.clone().unwrap_or_default();
                let label = match v.name.as_deref() {
                    Some(n) if !n.is_empty() => format!("{n}, <{item}>"),
                    _ => format!("<{item}>"),
                };
                push(Node::new(label, Kind::Video), Some(item));
            }
            PageElement::Group(g) => {
                for m in g.members.iter().flat_map(|l| l.iter()) {
                    self.element_nodes(m, target, at, out);
                }
            }
            _ => {}
        }
    }

    /// A timeline's rows: layers and frames (when shown), else its elements directly.
    fn timeline_nodes(&self, tref: &TimelineRef, tl: &Timeline) -> Vec<Node> {
        let mut layers_out = Vec::new();
        for (li, layer) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
            let mut frames_out = Vec::new();
            for (ki, f) in layer.frames.iter().flat_map(|l| l.iter()).enumerate() {
                let at = f.index.unwrap_or(0);
                let mut rows = Vec::new();
                let frame_target = Target::Frame {
                    timeline: tref.clone(),
                    layer: Some(li),
                    frame: at,
                };
                let here = format!(
                    "{} -> {} -> Frame {}",
                    match tref {
                        TimelineRef::Symbol(n) => n.as_str(),
                        TimelineRef::Scene(_) => tl.name.as_deref().unwrap_or_default(),
                    },
                    layer.name.as_deref().unwrap_or_default(),
                    at + 1
                );
                if self.show_scripts
                    && let Some(code) = f.script()
                {
                    let mut s = Node::new(format!("Actions for Frame {}", at + 1), Kind::Script);
                    s.target = Some(frame_target.clone());
                    s.children = script_lines(&code, &frame_target, &here);
                    s.path.clone_from(&here);
                    rows.push(s);
                }
                if self.show_sounds
                    && let Some(snd) = &f.sound_name
                {
                    let mut n = Node::new(snd.clone(), Kind::Sound);
                    n.target = Some(frame_target.clone());
                    n.item = Some(snd.clone());
                    n.path = format!("{here} -> {snd}");
                    rows.push(n);
                }
                for (ei, e) in f.elements.iter().flat_map(|l| l.iter()).enumerate() {
                    let t = Target::Element {
                        timeline: tref.clone(),
                        layer: li,
                        keyframe: ki,
                        element: ei,
                        frame: at,
                    };
                    self.element_nodes(e, &t, &here, &mut rows);
                }
                if rows.is_empty() {
                    continue;
                }
                if self.show_frames {
                    let mut n = Node::new(format!("Frame {}", at + 1), Kind::Frame);
                    n.target = Some(frame_target);
                    n.path = here;
                    n.children = rows;
                    frames_out.push(n);
                } else {
                    frames_out.extend(rows);
                }
            }
            if frames_out.is_empty() {
                continue;
            }
            if self.show_layers {
                let mut n = Node::new(layer.name.clone().unwrap_or_default(), Kind::Layer);
                n.children = frames_out;
                layers_out.push(n);
            } else {
                layers_out.extend(frames_out);
            }
        }
        layers_out
    }

    fn tree(&self, s: &Session) -> Node {
        let doc: &Document = &s.doc;
        let mut root = Node::new(s.name.clone(), Kind::Document);
        if self.movie_elements {
            let current = s.current_scene();
            for (i, t) in doc.scenes().enumerate() {
                if !self.all_scenes && i != current {
                    continue;
                }
                let mut n = Node::new(t.name.clone().unwrap_or_default(), Kind::Scene);
                n.target = Some(Target::Scene(i));
                n.path.clone_from(&n.label);
                n.children = self.timeline_nodes(&TimelineRef::Scene(i), t);
                root.children.push(n);
            }
        }
        if self.symbol_definitions {
            let mut defs = Node::new("Symbol Definition(s)", Kind::Definitions);
            let mut syms: Vec<_> = doc.symbols.values().collect();
            syms.sort_by_key(|f| f.item.name.clone().unwrap_or_default().to_lowercase());
            for f in syms {
                let name = f.item.name.clone().unwrap_or_default();
                let mut n = Node::new(name.clone(), Kind::Symbol);
                n.target = Some(Target::Symbol(name.clone()));
                n.item = Some(name.clone());
                n.path.clone_from(&name);
                if let Some(t) = f.item.timeline() {
                    n.children = self.timeline_nodes(&TimelineRef::Symbol(name), t);
                }
                defs.children.push(n);
            }
            if !defs.children.is_empty() {
                root.children.push(defs);
            }
        }
        root
    }

    /// Keeps the rows matching `find` (and those above them); a script with a line that does stays
    /// whole, as legacy 5.5 shows it.
    fn filter(n: Node, find: &str) -> Option<Node> {
        if find.is_empty() || n.label.to_lowercase().contains(find) {
            return Some(n);
        }
        if n.kind == Kind::Script {
            let found = (n.children.iter()).any(|c| c.label.to_lowercase().contains(find));
            return found.then_some(n);
        }
        let children: Vec<Node> = n
            .children
            .into_iter()
            .filter_map(|c| Self::filter(c, find))
            .collect();
        (!children.is_empty()).then_some(Node { children, ..n })
    }

    /// Every text field's text, a line each (Copy All Text to Clipboard).
    fn all_text(n: &Node, out: &mut Vec<String>) {
        if let Some(t) = &n.text {
            out.push(t.clone());
        }
        for c in &n.children {
            Self::all_text(c, out);
        }
    }

    /// Movie Explorer Settings (the sixth Show button), as legacy 5.5's: Show and Context ticks, OK
    /// and Cancel.
    fn settings_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut v) = self.settings else {
            return;
        };
        let mut done = None;
        crate::modal::alert(ctx, "movie-explorer-settings", |ui| {
            ui.heading("Movie Explorer Settings");
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.group(|ui| {
                        ui.label("Show");
                        egui::Grid::new("me-settings-show").show(ui, |ui| {
                            // Three columns, filled down as legacy 5.5 lays them out.
                            for row in 0..4 {
                                for col in 0..3 {
                                    let k = col * 4 + row;
                                    if k < 10 {
                                        ui.checkbox(&mut v[k], SETTINGS_LABELS[k]);
                                    } else {
                                        ui.label("");
                                    }
                                }
                                ui.end_row();
                            }
                        });
                    });
                    ui.group(|ui| {
                        ui.label("Context");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut v[10], SETTINGS_LABELS[10]);
                            ui.checkbox(&mut v[11], SETTINGS_LABELS[11]);
                        });
                    });
                });
                ui.vertical(|ui| {
                    if ui.button("OK").ok_clicked() {
                        done = Some(true);
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        done = Some(false);
                    }
                });
            });
        });
        match done {
            Some(true) => {
                self.apply_settings(v);
                self.settings = None;
            }
            Some(false) => self.settings = None,
            None => self.settings = Some(v),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, s: &Session) -> Option<ExplorerAct> {
        let mut out = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Show:").weak());
            // Each button sets its group of settings (on when all of them are).
            const GROUPS: [(&[usize], &str, &str); 5] = [
                (&[0], "Text", "Show Text"),
                (
                    &[1, 2, 6],
                    "Symbols",
                    "Show Buttons, Movie Clips, and Graphics",
                ),
                (&[4], "AS", "Show ActionScripts"),
                (&[3, 5, 7], "Media", "Show Video, Sounds, and Bitmaps"),
                (&[8, 9], "Frames", "Show Frames and Layers"),
            ];
            let mut v = self.settings_now();
            for (group, label, tip) in GROUPS {
                let on = group.iter().all(|&k| v[k]);
                if ui.selectable_label(on, label).on_hover_text(tip).clicked() {
                    for &k in group {
                        v[k] = !on;
                    }
                    self.apply_settings(v);
                }
            }
            if ui
                .button("…")
                .on_hover_text("Customize which items to show")
                .clicked()
            {
                self.settings = Some(self.settings_now());
            }
        });
        self.settings_dialog(ui.ctx());
        let tree = self.tree(s);
        if let Some(r) = ui.ctx().data_mut(|d| {
            let r = d.get_temp::<Reveal>(reveal_id());
            d.remove::<Reveal>(reveal_id());
            r
        }) {
            self.reveal(ui.ctx(), &tree, &r);
        }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Find:").weak());
            ui.add(egui::TextEdit::singleline(&mut self.find).desired_width(140.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::icons::menu_button(ui, crate::icons::Icon::PanelMenu, "Panel menu", |ui| {
                    if let Some(a) = self.options_menu(ui, s, &tree) {
                        out = Some(a);
                    }
                });
            });
        });
        ui.separator();
        let find = self.find.to_lowercase();
        let all = tree.clone();
        let Some(tree) = Self::filter(tree, &find) else {
            ui.weak("Nothing matches.");
            return out;
        };
        self.drawn.clear();
        // The line under the tree: where the row clicked last is.
        let line = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height((ui.available_height() - line).max(line))
            .show(ui, |ui| {
                // The document itself isn't a row: its scenes and the definitions are the top
                // level, as legacy 5.5 lists them.
                for (i, c) in tree.children.iter().enumerate() {
                    let mut path = vec![0, i];
                    if let Some(a) = self.node(ui, (s, &all), c, &mut path, !find.is_empty()) {
                        out = Some(a);
                    }
                }
            });
        if let Some((k, how)) = self.click.take()
            && let Some(a) = self.pick(k, how)
        {
            // A double-click's own act goes first.
            out = out.or(Some(a));
        }
        let at = self.selected.last().map_or("", |r| r.path.as_str());
        ui.add(egui::Label::new(at).truncate());
        out
    }

    /// Row `k` of those drawn clicked: the rows selected, and those on the stage.
    fn pick(&mut self, k: usize, how: Click) -> Option<ExplorerAct> {
        let row = self.drawn.get(k)?.clone();
        match how {
            Click::Alone => {
                self.anchor.clone_from(&row.id);
                self.selected = vec![row];
            }
            Click::Toggle => {
                self.anchor.clone_from(&row.id);
                match self.selected.iter().position(|r| r.id == row.id) {
                    Some(i) => {
                        self.selected.remove(i);
                    }
                    None => self.selected.push(row),
                }
            }
            Click::Range => {
                let from = (self.drawn.iter())
                    .position(|r| r.id == self.anchor)
                    .unwrap_or(k);
                self.selected = self.drawn[from.min(k)..=from.max(k)].to_vec();
                if from > k {
                    self.selected.reverse();
                }
            }
        }
        let targets: Vec<Target> = (self.selected.iter())
            .filter_map(|r| r.target.clone())
            .filter(|t| !matches!(t, Target::Symbol(_)))
            .collect();
        (!targets.is_empty()).then_some(ExplorerAct::Pick(targets))
    }

    /// Starts Rename on a row: a symbol's (instance or definition) renames the library symbol, a
    /// scene's the scene, a text field's changes its text. Returns whether the row has something to
    /// rename.
    fn rename(&mut self, s: &Session, row: &Row) -> bool {
        self.renaming = match (&row.target, &row.item) {
            (Some(Target::Scene(i)), _) => {
                let name = (s.doc.scenes().nth(*i)).and_then(|t| t.name.clone());
                Some((Renaming::Scene(*i), name.unwrap_or_default()))
            }
            (Some(t), _) if row.kind == Kind::Text => Some((
                Renaming::Text(t.clone()),
                row.text.clone().unwrap_or_default(),
            )),
            (_, Some(n)) => Some((
                Renaming::Symbol(n.clone()),
                n.rsplit('/').next().unwrap_or(n).to_owned(),
            )),
            _ => None,
        };
        self.rename_row.clone_from(&row.id);
        self.rename_focus = self.renaming.is_some();
        self.rename_focus
    }

    /// The field over the row being renamed, as legacy 5.5's: Enter or leaving it takes the name,
    /// Escape doesn't.
    fn rename_field(&mut self, ui: &mut egui::Ui) -> Option<ExplorerAct> {
        let (_, text) = self.renaming.as_mut()?;
        let mut field = egui::TextEdit::singleline(text)
            .id(egui::Id::new("movie-explorer rename"))
            .desired_width(f32::INFINITY)
            .show(ui);
        if std::mem::take(&mut self.rename_focus) {
            field.response.request_focus();
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(text.chars().count()),
            );
            field.state.cursor.set_char_range(Some(all));
            field.state.store(ui.ctx(), field.response.id);
            return None;
        }
        if !field.response.lost_focus() {
            return None;
        }
        let (what, to) = self.renaming.take()?;
        let to = to.trim().to_owned();
        if to.is_empty() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return None;
        }
        Some(match what {
            Renaming::Symbol(n) => ExplorerAct::Rename(n, to),
            Renaming::Scene(i) => ExplorerAct::RenameScene(i, to),
            Renaming::Text(t) => ExplorerAct::SetText(t, to),
        })
    }

    /// The panel menu (legacy 5.5's MENU 115), also a row's right-click menu.
    fn options_menu(&mut self, ui: &mut egui::Ui, s: &Session, tree: &Node) -> Option<ExplorerAct> {
        let mut out = None;
        let sel = self.selected.clone();
        let sel = sel.last().cloned();
        let target = sel.as_ref().and_then(|r| r.target.clone());
        let item = sel.as_ref().and_then(|r| r.item.clone());
        // Which items a row enables: a scene row none of the Go and Show items; Go to Symbol
        // Definition an instance row while the definitions are shown; Select Symbol Instances a
        // definition row; Edit in New Window either.
        let scene_row = matches!(target, Some(Target::Scene(_)));
        let definition_row = matches!(target, Some(Target::Symbol(_)));
        let instance_row = matches!(target, Some(Target::Element { .. }));
        if ui
            .add_enabled(
                target.is_some() && !scene_row,
                egui::Button::new("Go to Location"),
            )
            .clicked()
        {
            out = target.clone().map(ExplorerAct::Go);
            ui.close();
        }
        let symbol = item.as_ref().filter(|n| {
            s.doc
                .symbols
                .values()
                .any(|f| f.item.name.as_ref() == Some(n))
        });
        if ui
            .add_enabled(
                symbol.is_some() && instance_row && self.symbol_definitions,
                egui::Button::new("Go to Symbol Definition"),
            )
            .clicked()
        {
            out = symbol.cloned().map(ExplorerAct::EditSymbol);
            ui.close();
        }
        if ui
            .add_enabled(
                symbol.is_some() && definition_row,
                egui::Button::new("Select Symbol Instances"),
            )
            .clicked()
        {
            out = symbol.cloned().map(ExplorerAct::SelectInstances);
            ui.close();
        }
        if ui
            .add_enabled(
                item.is_some() && !scene_row,
                egui::Button::new("Show in Library"),
            )
            .clicked()
        {
            out = item.clone().map(ExplorerAct::FindInLibrary);
            ui.close();
        }
        ui.separator();
        let renames =
            symbol.is_some() || scene_row || sel.as_ref().is_some_and(|r| r.kind == Kind::Text);
        if ui
            .add_enabled(renames, egui::Button::new("Rename"))
            .clicked()
        {
            if let Some(r) = &sel {
                self.rename(s, r);
            }
            ui.close();
        }
        let element = target
            .clone()
            .filter(|t| matches!(t, Target::Element { .. }));
        // Edit in Place on a definition row: at the symbol's first instance in the current scene,
        // as legacy 5.5.
        let in_place = element.clone().or_else(|| match (&target, symbol) {
            (Some(Target::Symbol(_)), Some(n)) => first_instance(&s.doc, s.current_scene(), n),
            _ => None,
        });
        if ui
            .add_enabled(
                in_place.is_some() && symbol.is_some(),
                egui::Button::new("Edit in Place"),
            )
            .clicked()
        {
            out = in_place.map(ExplorerAct::EditInPlace);
            ui.close();
        }
        if ui
            .add_enabled(
                symbol.is_some() && (instance_row || definition_row),
                egui::Button::new("Edit in New Window"),
            )
            .clicked()
        {
            out = symbol.cloned().map(ExplorerAct::EditInNewWindow);
            ui.close();
        }
        ui.separator();
        ui.checkbox(&mut self.movie_elements, "Show Movie Elements");
        ui.checkbox(&mut self.symbol_definitions, "Show Symbol Definitions");
        ui.checkbox(&mut self.all_scenes, "Show All Scenes");
        ui.separator();
        if ui.button("Copy All Text to Clipboard").clicked() {
            let mut t = Vec::new();
            Self::all_text(tree, &mut t);
            ui.ctx().copy_text(t.join("\n"));
            ui.close();
        }
        for (label, op) in [
            ("Cut", EditOp::Cut),
            ("Copy", EditOp::Copy),
            ("Paste", EditOp::Paste),
            ("Clear", EditOp::Clear),
        ] {
            let on = match op {
                EditOp::Paste => target.is_some(),
                _ => element.is_some(),
            };
            if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                let rows = self.selected.iter().filter_map(|r| r.target.clone());
                out = Some(ExplorerAct::Edit(rows.collect(), op));
                ui.close();
            }
        }
        ui.separator();
        // The branches: the selected one opened or closed with what's in it, or
        // every other one closed.
        let mut all = Vec::new();
        branches(tree, &mut vec![0], &mut all);
        let picked: Option<Vec<usize>> = sel.as_ref().and_then(|r| {
            let mut paths = Vec::new();
            Self::paths(tree, &mut vec![0], &mut paths);
            paths.into_iter().find(|p| format!("{p:?}") == r.id)
        });
        let set = |ui: &egui::Ui, p: &[usize], open: bool| {
            let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                node_id(p),
                false,
            );
            st.set_open(open);
            st.store(ui.ctx());
        };
        for (label, mode) in [
            ("Expand Branch", 0),
            ("Collapse Branch", 1),
            ("Collapse Others", 2),
        ] {
            if ui
                .add_enabled(picked.is_some(), egui::Button::new(label))
                .clicked()
                && let Some(p) = &picked
            {
                for b in &all {
                    let inside = b.starts_with(p);
                    match mode {
                        0 if inside => set(ui, b, true),
                        1 if inside => set(ui, b, false),
                        2 if !p.starts_with(b) && !inside => set(ui, b, false),
                        _ => {}
                    }
                }
                ui.close();
            }
        }
        ui.separator();
        // Printing isn't SplashCraft's.
        ui.add_enabled(false, egui::Button::new("Print…"));
        out
    }

    /// Selects the row of `r`'s element and opens the branches above it.
    fn reveal(&mut self, ctx: &egui::Context, tree: &Node, r: &Reveal) {
        let mut paths = Vec::new();
        Self::paths(tree, &mut vec![0], &mut paths);
        let node_at = |p: &[usize]| p[1..].iter().try_fold(tree, |n, &i| n.children.get(i));
        let found = paths.into_iter().find(|p| {
            node_at(p).is_some_and(|n| {
                matches!(&n.target, Some(Target::Element { timeline, layer, keyframe, element, .. })
                    if (timeline, *layer, *keyframe, *element) == (&r.0, r.1, r.2, r.3))
            })
        });
        let Some(p) = found else { return };
        let Some(n) = node_at(&p) else { return };
        self.selected = vec![Row::new(&format!("{p:?}"), n)];
        self.anchor = format!("{p:?}");
        for k in 2..p.len() {
            let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
                ctx,
                node_id(&p[..k]),
                false,
            );
            st.set_open(true);
            st.store(ctx);
        }
    }

    /// Every node's path, depth first.
    fn paths(n: &Node, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        out.push(path.clone());
        for (i, c) in n.children.iter().enumerate() {
            path.push(i);
            Self::paths(c, path, out);
            path.pop();
        }
    }

    /// A row clicked (it is selected) or double-clicked (go there: a symbol is edited, a script
    /// shown in Actions, a scene's name or a field's text changed).
    fn clicked(
        &mut self,
        s: &Session,
        r: &egui::Response,
        (pid, slot): (&str, usize),
        n: &Node,
    ) -> Option<ExplorerAct> {
        let row = Row::new(pid, n);
        // A right-click selects the row (its menu acts on it), without going to it; those
        // selected stay so when it is one of them.
        if r.secondary_clicked() {
            match self.selected.iter().position(|x| x.id == pid) {
                Some(i) => {
                    let x = self.selected.remove(i);
                    self.selected.push(x);
                }
                None => self.selected = vec![row.clone()],
            }
            pid.clone_into(&mut self.anchor);
        }
        if r.clicked() {
            let m = r.ctx.input(|i| i.modifiers);
            let how = match () {
                () if m.shift => Click::Range,
                () if m.command => Click::Toggle,
                () => Click::Alone,
            };
            self.click = Some((slot, how));
        }
        if !r.double_clicked() {
            return None;
        }
        match (n.kind, n.target.clone()?) {
            (Kind::Instance, _) => n.item.clone().map(ExplorerAct::EditSymbol),
            (_, Target::Symbol(name)) => Some(ExplorerAct::EditSymbol(name)),
            (Kind::Script | Kind::Line, t) => Some(ExplorerAct::Script(t)),
            (Kind::Scene, _) => {
                self.rename(s, &row);
                None
            }
            (kind, t) => {
                if kind == Kind::Text {
                    self.rename(s, &row);
                }
                Some(ExplorerAct::Go(t))
            }
        }
    }

    fn node(
        &mut self,
        ui: &mut egui::Ui,
        (s, all): (&Session, &Node),
        n: &Node,
        path: &mut Vec<usize>,
        open: bool,
    ) -> Option<ExplorerAct> {
        let mut out = None;
        let selected = self.selected.iter().any(|r| r.id == format!("{path:?}"));
        let label = n.label.clone();
        let pid = format!("{path:?}");
        // Before what is in it, so that the rows are in the order seen.
        let slot = self.drawn.len();
        self.drawn.push(Row::new(&pid, n));
        let renaming = self.renaming.is_some() && self.rename_row == pid;
        if n.children.is_empty() && renaming {
            out = self.rename_field(ui);
        } else if n.children.is_empty() {
            let r = ui.selectable_label(selected, label);
            if let Some(a) = self.clicked(s, &r, (&pid, slot), n) {
                out = Some(a);
            }
            r.context_menu(|ui| {
                if let Some(a) = self.options_menu(ui, s, all) {
                    out = Some(a);
                }
            });
        } else {
            // Scenes, the definitions and scripts start open (a script shows its code).
            let default_open = open
                || matches!(
                    n.kind,
                    Kind::Document | Kind::Scene | Kind::Definitions | Kind::Script
                );
            let id = node_id(path);
            let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                default_open,
            );
            let state = if open {
                let mut st = state;
                st.set_open(true);
                st
            } else {
                state
            };
            let (_, header, body) = state
                .show_header(ui, |ui| {
                    if renaming {
                        out = self.rename_field(ui);
                        None
                    } else {
                        Some(ui.selectable_label(selected, label))
                    }
                })
                .body(|ui| {
                    let mut inner = None;
                    for (k, c) in n.children.iter().enumerate() {
                        path.push(k);
                        if let Some(a) = self.node(ui, (s, all), c, path, open) {
                            inner = Some(a);
                        }
                        path.pop();
                    }
                    inner
                });
            if let Some(r) = &header.inner {
                if let Some(a) = self.clicked(s, r, (&pid, slot), n) {
                    out = Some(a);
                }
                r.context_menu(|ui| {
                    if let Some(a) = self.options_menu(ui, s, all) {
                        out = Some(a);
                    }
                });
            }
            if let Some(b) = body
                && let Some(a) = b.inner
            {
                out = Some(a);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Movie Explorer Settings' ticks in the dialog's order, and instances shown by their symbol's
    /// type.
    #[test]
    fn settings_as_legacy() {
        let mut me = MovieExplorer::default();
        // Legacy 5.5's ticks in the probe: Text, Buttons, Movie clips, ActionScript, Graphics;
        // Movie elements.
        let v = [
            true, true, true, false, true, false, true, false, false, false, true, false,
        ];
        me.apply_settings(v);
        assert!(me.show_text && me.show_buttons && me.show_movie_clips && me.show_graphics);
        assert!(!me.show_video && !me.show_bitmaps && !me.show_sounds);
        assert!(!me.show_layers && !me.show_frames && me.movie_elements);
        me.show_graphics = false;
        assert!(!me.shows_instance(Some("graphic")));
        assert!(me.shows_instance(Some("button")) && me.shows_instance(None));
        assert_eq!(SETTINGS_LABELS[3], "Video");
        assert!(!me.settings_now()[6]);
    }

    /// An instance is listed under its scene and its symbol's definition; Go to Location and
    /// Select Symbol Instances select it.
    #[test]
    fn tree_and_go() {
        let mut s = Session::new("t.fla".into(), Document::new_blank("t"), None);
        s.object_drawing = true;
        s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
            .unwrap();
        s.selection = vec![ide_render::ElementRef {
            layer: 0,
            keyframe: 0,
            element: 0,
        }];
        s.convert_to_symbol(
            "Box",
            ide_command::symbol::Kind::MovieClip,
            Default::default(),
            1,
        )
        .unwrap();
        let me = MovieExplorer {
            symbol_definitions: true,
            ..MovieExplorer::default()
        };
        let tree = me.tree(&s);
        let scene = tree.children[0].clone();
        assert_eq!(scene.label, "Scene 1");
        assert_eq!(scene.children[0].label, "Box");
        assert_eq!(tree.children[1].children[0].label, "Box");
        let found = MovieExplorer::filter(tree.clone(), "box").unwrap();
        assert_eq!(found.children.len(), 2);
        assert!(MovieExplorer::filter(tree.clone(), "nothing").is_none());
        s.selection.clear();
        s.explore(ExplorerAct::Go(scene.children[0].target.clone().unwrap()));
        assert_eq!(s.selection.len(), 1);
        s.selection.clear();
        s.explore(ExplorerAct::SelectInstances("Box".into()));
        assert_eq!(s.selection.len(), 1);
        s.explore(ExplorerAct::EditSymbol("Box".into()));
        assert_eq!(s.current().timeline, TimelineRef::Symbol("Box".into()));
    }
    /// A document as legacy 5.5's Movie Explorer showed it: the rows' names
    /// and paths, clicks with and without Shift, double-clicks, and Find in a long script.
    #[test]
    fn rows_as_legacy() {
        let mut s = Session::new("t.fla".into(), Document::new_blank("t"), None);
        s.run_jsfl(
            "var d = fl.getDocumentDOM(); var tl = d.getTimeline();\n\
             d.library.addNewItem('movie clip', 'Clip'); d.library.addNewItem('graphic', 'Gfx');\n\
             d.library.addItemToDocument({x: 100, y: 100}, 'Clip');\n\
             d.library.addItemToDocument({x: 300, y: 100}, 'Gfx');\n\
             d.addNewText({left: 60, top: 200, right: 200, bottom: 230}, 'abc def');\n\
             d.selectNone(); var c = [];\n\
             for (var i = 1; i <= 60; i++) c.push('trace(' + i + ');');\n\
             tl.layers[0].frames[0].actionScript = c.join('\\n');\n\
             tl.insertKeyframe(9); d.addNewScene('Second'); d.editScene(0);",
        )
        .unwrap();
        s.set_frame(0);
        let mut me = MovieExplorer {
            all_scenes: true,
            ..MovieExplorer::default()
        };
        let tree = me.tree(&s);
        let scene = &tree.children[0];
        assert_eq!(scene.children[0].children.len(), 60);
        assert_eq!(
            scene.children[0].children[3].path,
            "Scene 1 -> Layer 1 -> Frame 1"
        );
        let find = MovieExplorer::filter(tree.clone(), "trace(55)").unwrap();
        assert_eq!(find.children[0].children[0].children.len(), 60);
        let text = (scene.children.iter())
            .find(|n| n.kind == Kind::Text)
            .unwrap();
        assert!(text.label.starts_with("abc def, (") && text.label.ends_with(" pts)"));
        assert!(text.children.is_empty());
        assert_eq!(text.path, "Scene 1 -> Layer 1 -> Frame 1 -> abc def");

        // The rows as drawn: the scene, its script shut, three elements in each keyframe.
        me.drawn = std::iter::once(scene)
            .chain(&scene.children)
            .chain(std::iter::once(&tree.children[1]))
            .enumerate()
            .map(|(i, n)| Row::new(&i.to_string(), n))
            .collect();
        assert_eq!(me.drawn.len(), 9);
        let at = |me: &MovieExplorer, frame: u32, kind: Kind| {
            (me.drawn.iter())
                .position(|r| {
                    r.kind == kind
                        && matches!(&r.target, Some(Target::Element { frame: f, .. }) if *f == frame)
                })
                .unwrap()
        };
        let click = |me: &mut MovieExplorer, s: &mut Session, k: usize, how: Click| {
            if let Some(a) = me.pick(k, how) {
                s.explore(a);
            }
            (s.current_scene(), s.current().frame, s.selection.len())
        };
        assert_eq!(click(&mut me, &mut s, 2, Click::Alone), (0, 0, 1));
        assert_eq!(click(&mut me, &mut s, 3, Click::Range), (0, 0, 2));
        // Down to frame 10's: the playhead stays, so only frame 1's are selected.
        assert_eq!(click(&mut me, &mut s, 7, Click::Range), (0, 0, 3));
        assert_eq!(me.selected.len(), 6);
        let late = at(&me, 9, Kind::Text);
        assert_eq!(click(&mut me, &mut s, late, Click::Alone), (0, 0, 0));
        assert!(me.selected[0].path.contains("Frame 10"));
        assert_eq!(click(&mut me, &mut s, 2, Click::Toggle), (0, 0, 1));
        assert_eq!(me.selected.len(), 2);
        // Frame 1's script: what the frame holds.
        assert_eq!(click(&mut me, &mut s, 1, Click::Alone), (0, 0, 3));
        // A scene's row goes there, and an element's back.
        assert_eq!(click(&mut me, &mut s, 8, Click::Alone), (1, 0, 0));
        assert_eq!(click(&mut me, &mut s, 2, Click::Alone), (0, 0, 1));
        // Go to Location moves the playhead.
        s.explore(ExplorerAct::Go(me.drawn[late].target.clone().unwrap()));
        assert_eq!((s.current().frame, s.selection.len()), (9, 1));
        // A text row's Rename is its text.
        let row = me.drawn[late].clone();
        assert!(me.rename(&s, &row));
        let Some((Renaming::Text(_), t)) = &me.renaming else {
            panic!("its text");
        };
        assert_eq!(t, "abc def");
        s.set_text_at(&s.path(s.selection[0]), "xyz").unwrap();
        let tree = me.tree(&s);
        let now: Vec<_> = (tree.children[0].children.iter())
            .filter_map(|n| n.text.as_deref())
            .collect();
        assert_eq!(now.len(), 2);
        assert!(now.contains(&"xyz") && now.contains(&"abc def"));
    }
    /// A text row double-clicked is edited in the row, its text selected: Enter changes the field's
    /// text, Escape leaves it.
    #[test]
    fn text_edited_in_its_row() {
        let mut s = Session::new("t.fla".into(), Document::new_blank("t"), None);
        s.text_new((150.0, 150.0), None).unwrap();
        s.text_type("abc def");
        s.text_end();
        let mut me = MovieExplorer::default();
        let ctx = egui::Context::default();
        let time = std::cell::Cell::new(0.0);
        let frame = |me: &mut MovieExplorer, s: &mut Session, events: Vec<egui::Event>| {
            time.set(time.get() + 0.05);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(500.0, 400.0),
                )),
                time: Some(time.get()),
                events,
                ..Default::default()
            };
            let mut act = None;
            let mut out = ctx.run_ui(input, |ui| {
                if let Some(a) = me.show(ui, s) {
                    act = Some(a);
                }
            });
            out.textures_delta.clear();
            if let Some(a) = act.clone() {
                s.explore(a);
            }
            let at = (out.shapes.iter()).find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with("abc def, (") => {
                    Some(t.pos + egui::vec2(8.0, 6.0))
                }
                _ => None,
            });
            (act, at)
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for (end, changed) in [(egui::Key::Escape, false), (egui::Key::Enter, true)] {
            time.set(time.get() + 2.0);
            frame(&mut me, &mut s, vec![]);
            let at = frame(&mut me, &mut s, vec![]).1.expect("the text's row");
            frame(&mut me, &mut s, vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false, true, false] {
                let e = egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(&mut me, &mut s, vec![e]);
            }
            for _ in 0..4 {
                frame(&mut me, &mut s, vec![]);
            }
            assert!(me.renaming.is_some(), "still open");
            frame(&mut me, &mut s, vec![egui::Event::Text("xyz".into())]);
            let mut acts = vec![frame(&mut me, &mut s, vec![key(end)]).0];
            acts.push(frame(&mut me, &mut s, vec![]).0);
            assert!(me.renaming.is_none());
            let set = (acts.iter().flatten())
                .any(|a| matches!(a, ExplorerAct::SetText(_, t) if t == "xyz"));
            assert_eq!(set, changed);
        }
    }
}
