//! Panel docking and workspaces, as legacy 5.5 has them (PLAN M7): every panel, the Tools panel
//! included, is a tab that can be dragged to another group (joining it), beside one (a new group),
//! or out into a window of its own; groups collapse; columns of icons open their panels as flyouts;
//! and the whole arrangement is a workspace: legacy 5.5's built-in ones (Animator, Classic, Debug,
//! Designer, Developer, Essentials, Small Screen, arranged as legacy 5.5's own workspace files
//! arrange them) or the user's, saved in the settings folder.
//!
//! Docking itself is `egui_dock`'s.

use egui_dock::{DockState, NodeIndex};
use serde::{Deserialize, Serialize};

/// A dockable panel.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Pane {
    /// The document: edit bar and stage.
    Stage,
    Tools,
    Timeline,
    Output,
    CompilerErrors,
    MotionEditor,
    /// A panel of the right-hand set, by its tab title (`PANEL_TABS`).
    Panel(String),
    /// A column of panels collapsed to icons: groups of panels.
    Icons(Vec<Vec<Pane>>),
    /// A Window SWF panel, by its SWF's file name without ".swf" (`swf_panels`).
    Swf(String),
    /// A Library panel opened with New library panel, by its number.
    Library(u32),
}

impl Pane {
    pub fn title(&self) -> String {
        match self {
            Pane::Stage => "Stage".into(),
            Pane::Tools => "TOOLS".into(),
            Pane::Timeline => "TIMELINE".into(),
            Pane::Output => "OUTPUT".into(),
            Pane::CompilerErrors => "COMPILER ERRORS".into(),
            Pane::MotionEditor => "MOTION EDITOR".into(),
            Pane::Panel(t) => t.clone(),
            Pane::Icons(_) => String::new(),
            Pane::Swf(f) => f.to_uppercase(),
            Pane::Library(_) => "LIBRARY".into(),
        }
    }

    /// Kept at a width of its own when the window resizes (an icon column, Tools).
    pub fn fixed_width(&self) -> Option<f32> {
        match self {
            Pane::Icons(_) => Some(36.0),
            Pane::Tools => Some(36.0),
            _ => None,
        }
    }

    pub fn contains(&self, p: &Pane) -> bool {
        self == p || matches!(self, Pane::Icons(groups) if groups.iter().flatten().any(|q| q == p))
    }
}

fn panel(t: &str) -> Pane {
    Pane::Panel(t.into())
}

/// Legacy 5.5's panel ids in its workspace files, as our panes (`None`: a panel SplashCraft doesn't
/// have, such as Kuler or the debug panels; `64` is the Project panel).
fn legacy_pane(id: &str) -> Option<Pane> {
    Some(match id {
        "tools" => Pane::Tools,
        "drovertimeline" => Pane::Timeline,
        "output" => Pane::Output,
        "compiler errors" => Pane::CompilerErrors,
        "keyframeeditor" => Pane::MotionEditor,
        "droverproperties" => panel("PROPERTIES"),
        "droverlibrary" => panel("LIBRARY"),
        "64" => panel("PROJECT"),
        "drovercolor" | "mixer" => panel("COLOR"),
        "droverswatch" | "swatches" => panel("SWATCHES"),
        "droveralign" | "align" => panel("ALIGN"),
        "droverinfo" | "info" => panel("INFO"),
        "transform" => panel("TRANSFORM"),
        "scene" => panel("SCENE"),
        "components" => panel("COMPONENTS"),
        "65" => panel("CODE SNIPPETS"),
        "drovermotionpresets" => panel("MOTION PRESETS"),
        "actions" => panel("ACTIONS"),
        _ => return None,
    })
}

/// A column (or a row, at the top or bottom) of groups.
struct Frame {
    /// Pixels across (width; height at the top or bottom).
    size: f32,
    icons: bool,
    groups: Vec<Vec<&'static str>>,
}

/// A workspace's arrangement around the stage: left and right columns from the window's
/// edge in, rows above and below the stage.
struct Layout {
    left: Vec<Frame>,
    right: Vec<Frame>,
    top: Vec<Frame>,
    bottom: Vec<Frame>,
}

fn fr(size: f32, icons: bool, groups: &[&[&'static str]]) -> Frame {
    Frame {
        size,
        icons,
        groups: groups.iter().map(|g| g.to_vec()).collect(),
    }
}

/// The built-in workspaces, in legacy 5.5's menu order.
pub const BUILT_IN: [&str; 7] = [
    "Animator",
    "Classic",
    "Debug",
    "Designer",
    "Developer",
    "Essentials",
    "Small Screen",
];

const COLOR: &[&str] = &["drovercolor", "droverswatch"];
const ALIGN: &[&str] = &["droveralign", "droverinfo", "transform"];
const DEV: &[&str] = &["65", "components", "drovermotionpresets"];
const BOTTOM: &[&str] = &[
    "drovertimeline",
    "output",
    "compiler errors",
    "keyframeeditor",
];

/// A built-in workspace's arrangement (legacy 5.5's `Configuration/Workspace/<name>.xml`, its
/// floating panels left out).
fn built_in(name: &str) -> Option<Layout> {
    Some(match name {
        "Essentials" => Layout {
            left: vec![],
            right: vec![
                fr(36.0, false, &[&["tools"]]),
                fr(282.0, false, &[&["droverproperties", "droverlibrary"]]),
                fr(36.0, true, &[COLOR, ALIGN, DEV, &["64"]]),
            ],
            top: vec![],
            bottom: vec![fr(200.0, false, &[BOTTOM])],
        },
        "Classic" => Layout {
            left: vec![fr(36.0, false, &[&["tools"]])],
            right: vec![
                fr(282.0, false, &[&["droverproperties", "droverlibrary"]]),
                fr(36.0, true, &[COLOR, ALIGN, DEV, &["64"]]),
            ],
            top: vec![fr(200.0, false, &[BOTTOM])],
            bottom: vec![],
        },
        "Animator" => Layout {
            left: vec![fr(
                212.0,
                false,
                &[
                    &["mixer", "swatches"],
                    &["align", "transform", "info"],
                    &["scene"],
                ],
            )],
            right: vec![fr(
                354.0,
                false,
                &[&["droverproperties"], &["droverlibrary", "64"]],
            )],
            top: vec![fr(
                286.0,
                false,
                &[
                    &["drovertimeline", "output", "compiler errors", "actions"],
                    &["keyframeeditor"],
                    &["tools"],
                ],
            )],
            bottom: vec![],
        },
        "Debug" => Layout {
            left: vec![
                fr(
                    212.0,
                    false,
                    &[&["debug console"], &["variables"], &["drovertimeline"]],
                ),
                fr(200.0, false, &[&["tools"]]),
            ],
            right: vec![],
            top: vec![],
            bottom: vec![fr(173.0, false, &[&["output", "compiler errors"]])],
        },
        "Designer" => Layout {
            left: vec![
                fr(36.0, false, &[&["tools"]]),
                fr(282.0, false, &[&["droverproperties"]]),
            ],
            right: vec![fr(212.0, false, &[&["droverlibrary", "64"], ALIGN, COLOR])],
            top: vec![fr(
                143.0,
                false,
                &[&[
                    "drovertimeline",
                    "keyframeeditor",
                    "output",
                    "compiler errors",
                ]],
            )],
            bottom: vec![],
        },
        "Developer" => Layout {
            left: vec![fr(
                231.0,
                false,
                &[&["64"], &["droverlibrary", "components"]],
            )],
            right: vec![fr(282.0, false, &[&["droverproperties"]])],
            top: vec![fr(47.0, false, &[&["tools"]])],
            bottom: vec![fr(
                203.0,
                false,
                &[
                    &["compiler errors", "output", "drovertimeline"],
                    &["droveralign"],
                ],
            )],
        },
        "Small Screen" => Layout {
            left: vec![fr(58.0, false, &[&["tools"]])],
            right: vec![
                fr(
                    36.0,
                    true,
                    &[&["droverproperties", "droverlibrary"], &["actions"]],
                ),
                fr(36.0, true, &[COLOR, ALIGN, DEV, &["64"]]),
            ],
            top: vec![],
            bottom: vec![fr(134.0, false, &[BOTTOM])],
        },
        _ => return None,
    })
}

/// A group's panes (those SplashCraft has).
fn group(g: &[&str]) -> Vec<Pane> {
    g.iter().filter_map(|id| legacy_pane(id)).collect()
}

/// A frame's leaves: an icon column is one leaf; else one leaf per group.
fn frame_tabs(f: &Frame) -> Vec<Vec<Pane>> {
    if f.icons {
        let groups: Vec<Vec<Pane>> = f
            .groups
            .iter()
            .map(|g| group(g))
            .filter(|g| !g.is_empty())
            .collect();
        if groups.is_empty() {
            vec![]
        } else {
            vec![vec![Pane::Icons(groups)]]
        }
    } else {
        f.groups
            .iter()
            .map(|g| group(g))
            .filter(|g| !g.is_empty())
            .collect()
    }
}

/// The dock for a built-in workspace in a window `size` big.
pub fn workspace(name: &str, size: egui::Vec2) -> Option<DockState<Pane>> {
    let l = built_in(name)?;
    let mut dock = DockState::new(vec![Pane::Stage]);
    let (mut w, mut h) = (size.x.max(400.0), size.y.max(300.0));
    let tree = dock.main_surface_mut();
    let mut stage = NodeIndex::root();
    // Columns, from the window's edges in: each splits the stage's node.
    let mut put_column = |stage: &mut NodeIndex, f: &Frame, right: bool, w: &mut f32| {
        let leaves = frame_tabs(f);
        let Some((first, rest)) = leaves.split_first() else {
            return;
        };
        let [old, new] = if right {
            tree.split_right(
                *stage,
                ((*w - f.size) / *w).clamp(0.05, 0.95),
                first.clone(),
            )
        } else {
            tree.split_left(*stage, (f.size / *w).clamp(0.05, 0.95), first.clone())
        };
        *stage = old;
        *w -= f.size;
        // Its other groups below the first.
        let mut at = new;
        let n = rest.len() as f32 + 1.0;
        for (k, g) in rest.iter().enumerate() {
            let [top, below] = tree.split_below(at, 1.0 / (n - k as f32), g.clone());
            let _ = top;
            at = below;
        }
    };
    for f in &l.right {
        put_column(&mut stage, f, true, &mut w);
    }
    for f in &l.left {
        put_column(&mut stage, f, false, &mut w);
    }
    // Rows above and below the stage: their groups side by side.
    let mut put_row = |stage: &mut NodeIndex, f: &Frame, above: bool, h: &mut f32| {
        let leaves = frame_tabs(f);
        let Some((first, rest)) = leaves.split_first() else {
            return;
        };
        let [old, new] = if above {
            tree.split_above(*stage, (f.size / *h).clamp(0.05, 0.95), first.clone())
        } else {
            tree.split_below(
                *stage,
                ((*h - f.size) / *h).clamp(0.05, 0.95),
                first.clone(),
            )
        };
        *stage = old;
        *h -= f.size;
        let mut at = new;
        let n = rest.len() as f32 + 1.0;
        for (k, g) in rest.iter().enumerate() {
            // The Tools panel in a row stays narrow.
            let frac = if g == &vec![Pane::Tools] {
                0.9
            } else {
                1.0 / (n - k as f32)
            };
            let [_, right] = tree.split_right(at, frac, g.clone());
            at = right;
        }
    };
    for f in &l.top {
        put_row(&mut stage, f, true, &mut h);
    }
    for f in &l.bottom {
        put_row(&mut stage, f, false, &mut h);
    }
    // Icon columns and the Tools panel show no tab bar.
    for (_, leaf) in dock.iter_leaves_mut() {
        if leaf.tabs.len() == 1 && leaf.tabs[0].fixed_width().is_some() {
            leaf.tab_bar_hidden = true;
        }
    }
    Some(dock)
}

/// After a drag: a fixed-width pane (Tools, an icon column) that came back to the main dock takes
/// its own narrow column again, as legacy 5.5's: alone in its leaf without a tab bar (then
/// [`pin_widths`] holds its width), and split out beside a group it was dropped into.
pub fn settle_fixed(dock: &mut DockState<Pane>) {
    // Dropped into another group: out into a column of its own to the group's right.
    let mut moves = Vec::new();
    for (path, leaf) in dock.iter_leaves() {
        if path.surface != egui_dock::SurfaceIndex::main() || leaf.tabs.len() < 2 {
            continue;
        }
        if let Some((i, t)) = leaf
            .tabs
            .iter()
            .enumerate()
            .find(|(_, t)| t.fixed_width().is_some())
        {
            moves.push((path, egui_dock::TabIndex(i), t.clone()));
        }
    }
    for (path, tab, pane) in moves.into_iter().rev() {
        dock.remove_tab(egui_dock::TabPath::new(path.surface, path.node, tab));
        let tree = dock.main_surface_mut();
        if tree.leaf(path.node).is_ok() {
            tree.split_right(path.node, 0.97, vec![pane]);
        }
    }
    for (path, leaf) in dock.iter_leaves_mut() {
        if path.surface == egui_dock::SurfaceIndex::main()
            && leaf.tabs.len() == 1
            && leaf.tabs[0].fixed_width().is_some()
        {
            leaf.tab_bar_hidden = true;
        }
    }
}

/// The width a subtree of the main dock needs, when it's all fixed-width columns (an icon
/// column, Tools, or those side by side): else `None`.
fn want_width(tree: &egui_dock::Tree<Pane>, k: NodeIndex, tools: f32) -> Option<f32> {
    if k.0 >= tree.len() {
        return None;
    }
    match &tree[k] {
        egui_dock::Node::Leaf(leaf) => match leaf.tabs.as_slice() {
            [Pane::Tools] if leaf.tab_bar_hidden => Some(tools),
            [only] if leaf.tab_bar_hidden => only.fixed_width(),
            _ => None,
        },
        egui_dock::Node::Horizontal(_) => {
            Some(want_width(tree, k.left(), tools)? + want_width(tree, k.right(), tools)?)
        }
        egui_dock::Node::Vertical(_) => {
            Some(want_width(tree, k.left(), tools)?.max(want_width(tree, k.right(), tools)?))
        }
        _ => None,
    }
}

/// The height a subtree needs when it's the Tools panel alone (`tools` tall, its content
/// from the last frame), so it docked above or below other panels takes just that.
fn want_height(tree: &egui_dock::Tree<Pane>, k: NodeIndex, tools: f32) -> Option<f32> {
    if k.0 >= tree.len() {
        return None;
    }
    match &tree[k] {
        egui_dock::Node::Leaf(leaf) => match leaf.tabs.as_slice() {
            [Pane::Tools] if leaf.tab_bar_hidden && tools > 0.0 => Some(tools),
            _ => None,
        },
        _ => None,
    }
}

/// Keeps fixed-width leaves (icon columns, Tools) at their width as the window resizes:
/// the fractions of the splits beside them, from the last frame's rectangles. Where both
/// sides are fixed (Tools dropped beside an icon column), the split's parent makes room
/// for both. The Tools panel above or below other panels gets its content's height
/// (`tools_height`, 0 when not known). The Tools panel's width is `tools_width` (wider
/// for more columns of buttons when its height is short).
pub fn pin_widths(dock: &mut DockState<Pane>, tools_height: f32, tools_width: f32) {
    let tree = dock.main_surface_mut();
    let n = tree.len();
    for i in 0..n {
        let idx = NodeIndex(i);
        let (left, right) = (idx.left(), idx.right());
        if left.0 >= n || right.0 >= n {
            continue;
        }
        match &tree[idx] {
            egui_dock::Node::Horizontal(split) => {
                let w = split.rect.width();
                if w < 1.0 {
                    continue;
                }
                let (fl, fr) = (
                    want_width(tree, left, tools_width),
                    want_width(tree, right, tools_width),
                );
                let fraction = if let Some(px) = fr.filter(|_| fl.is_none()) {
                    ((w - px) / w).clamp(0.05, 0.98)
                } else if let Some(px) = fl {
                    (px / w).clamp(0.02, 0.98)
                } else {
                    continue;
                };
                if let egui_dock::Node::Horizontal(split) = &mut tree[idx] {
                    split.fraction = fraction;
                }
            }
            egui_dock::Node::Vertical(split) => {
                let h = split.rect.height();
                if h < 1.0 {
                    continue;
                }
                let (ft, fb) = (
                    want_height(tree, left, tools_height),
                    want_height(tree, right, tools_height),
                );
                // Not taller than the space there is.
                let fraction = if let Some(px) = ft {
                    (px / h).clamp(0.05, 0.9)
                } else if let Some(px) = fb {
                    ((h - px) / h).clamp(0.1, 0.95)
                } else {
                    continue;
                };
                if let egui_dock::Node::Vertical(split) = &mut tree[idx] {
                    split.fraction = fraction;
                }
            }
            _ => {}
        }
    }
}

/// How close (points) to the dock's left or right edge a dragged Tools panel docks as a
/// full-height column there.
pub const EDGE_REACH: f32 = 12.0;

/// The edge of the main dock area `at` is within reach of: its x and whether it's the left.
pub fn edge_at(dock: &DockState<Pane>, at: egui::Pos2) -> Option<(egui::Rect, bool)> {
    let r = dock.main_surface().root_node()?.rect()?;
    if !r.expand(EDGE_REACH).contains(at) {
        return None;
    }
    if at.x <= r.left() + EDGE_REACH {
        Some((r, true))
    } else if at.x >= r.right() - EDGE_REACH {
        Some((r, false))
    } else {
        None
    }
}

/// A fixed-width pane (Tools) let go at the dock's left or right edge: wherever the drop put it, it
/// becomes a full-height column along that edge, as legacy 5.5 docks to the window's edge (where
/// Classic keeps Tools). True when it moved.
pub fn dock_to_edge(dock: &mut DockState<Pane>, p: &Pane, at: egui::Pos2) -> bool {
    let Some(px) = p.fixed_width() else {
        return false;
    };
    let Some((r, left)) = edge_at(dock, at) else {
        return false;
    };
    let Some(path) = dock.find_tab(p) else {
        return false;
    };
    dock.remove_tab(path);
    let tree = dock.main_surface_mut();
    let root = NodeIndex::root();
    let w = r.width().max(1.0);
    let [_, new] = if tree.root_node().is_none() {
        tree.push_to_first_leaf(p.clone());
        return true;
    } else if left {
        tree.split_left(root, (px / w).clamp(0.02, 0.5), vec![p.clone()])
    } else {
        tree.split_right(root, ((w - px) / w).clamp(0.5, 0.98), vec![p.clone()])
    };
    if let Some(leaf) = tree[new].get_leaf_mut() {
        leaf.tab_bar_hidden = true;
    }
    true
}

/// Where a pane is: in the dock (its tab path), in an icon column, or nowhere.
pub enum Found {
    Tab(egui_dock::TabPath),
    Icon(egui_dock::TabPath),
    None,
}

pub fn find(dock: &DockState<Pane>, p: &Pane) -> Found {
    for (path, tab) in dock.iter_all_tabs() {
        if tab == p {
            return Found::Tab(path);
        }
        if matches!(tab, Pane::Icons(_)) && tab.contains(p) {
            return Found::Icon(path);
        }
    }
    Found::None
}

/// Workspace Accessibility's Forward / Backward Panel Focus (legacy 3 help: the Timeline first,
/// then the docked panels right to left and top to bottom, then the floating ones): focuses the
/// next (`forward`) or previous panel group after the focused one. `false` when there is none.
pub fn panel_focus(dock: &mut DockState<Pane>, forward: bool) -> bool {
    let mut groups: Vec<(egui_dock::NodePath, (usize, u8, i32, i32))> = dock
        .iter_leaves()
        .filter(|(_, l)| {
            l.tabs
                .get(l.active.0)
                .is_some_and(|t| !matches!(t, Pane::Stage | Pane::Icons(_)))
        })
        .map(|(path, l)| {
            let timeline = l.tabs.get(l.active.0) == Some(&Pane::Timeline);
            let key = (
                path.surface.0,
                u8::from(!timeline),
                -(l.rect.right().round() as i32),
                l.rect.top().round() as i32,
            );
            (path, key)
        })
        .collect();
    if groups.is_empty() {
        return false;
    }
    groups.sort_by_key(|(_, k)| *k);
    let now = dock.focused_leaf();
    let at = now.and_then(|f| groups.iter().position(|(p, _)| *p == f));
    let n = groups.len();
    let next = match (at, forward) {
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    dock.set_focused_node_and_surface(groups[next].0);
    true
}

/// Focuses the stage's panel group (Select Stage).
pub fn focus_stage(dock: &mut DockState<Pane>) {
    let stage = dock
        .iter_leaves()
        .find(|(_, l)| l.tabs.contains(&Pane::Stage))
        .map(|(p, _)| p);
    if let Some(p) = stage {
        dock.set_focused_node_and_surface(p);
    }
}

/// Shows pane `p`: its tab made the active one, or (closed) it opens in a window of its own, as
/// legacy 5.5 opens a closed panel. Returns `Some(path)` of an icon column holding it (the caller
/// opens its flyout).
pub fn show(dock: &mut DockState<Pane>, p: Pane, at: egui::Rect) -> Option<egui_dock::TabPath> {
    match find(dock, &p) {
        Found::Tab(path) => {
            let _ = dock.set_active_tab(path);
            dock.set_focused_node_and_surface(path.node_path());
            None
        }
        Found::Icon(path) => Some(path),
        Found::None => {
            let s = dock.add_window(vec![p]);
            if let Some(w) = dock.get_window_state_mut(s) {
                w.set_position(at.min);
                w.set_size(at.size());
            }
            None
        }
    }
}

/// Every tab's place: its surface and the tabs of its group.
pub fn places(dock: &DockState<Pane>) -> Vec<(Pane, egui_dock::SurfaceIndex, Vec<Pane>)> {
    let mut out = Vec::new();
    for (path, leaf) in dock.iter_leaves() {
        for t in &leaf.tabs {
            out.push((t.clone(), path.surface, leaf.tabs.clone()));
        }
    }
    out
}

/// Dragged tab `p`, if the drag just docked it (into the main area or another group: its surface or
/// its group changed), goes into a window of its own at `at` instead (Ctrl held while dragging, as
/// legacy 5.5 does).
pub fn float_moved(
    dock: &mut DockState<Pane>,
    before: &[(Pane, egui_dock::SurfaceIndex, Vec<Pane>)],
    p: &Pane,
    at: egui::Pos2,
) {
    let place = |v: &[(Pane, egui_dock::SurfaceIndex, Vec<Pane>)]| {
        v.iter()
            .find(|(q, _, _)| q == p)
            .map(|(_, s, g)| (*s, g.clone()))
    };
    let (Some((s0, g0)), Some((s1, g1))) = (place(before), place(&places(dock))) else {
        return;
    };
    let alone_in_window = s1 != egui_dock::SurfaceIndex::main() && g1.len() == 1;
    if (s0 == s1 && g0 == g1) || alone_in_window || *p == Pane::Stage {
        return;
    }
    close(dock, p);
    let w = dock.add_window(vec![p.clone()]);
    if let Some(ws) = dock.get_window_state_mut(w) {
        ws.set_position(at);
        ws.set_size(egui::vec2(300.0, 300.0));
    }
}

/// Closes pane `p` wherever it is (a tab, or a panel in an icon column).
pub fn close(dock: &mut DockState<Pane>, p: &Pane) {
    let mut gone = None;
    for (path, tab) in dock.iter_all_tabs_mut() {
        if tab == p {
            gone = Some(path);
            break;
        }
        if let Pane::Icons(groups) = tab {
            for g in groups.iter_mut() {
                g.retain(|q| q != p);
            }
            groups.retain(|g| !g.is_empty());
        }
    }
    if let Some(path) = gone {
        dock.remove_tab(path);
    }
}

/// `dock` ready to save: rectangles (computed each frame, infinite before the first)
/// cleared, as JSON has no infinity.
fn for_saving(dock: &DockState<Pane>) -> DockState<Pane> {
    let mut d = dock.clone();
    for (_, n) in d.iter_all_nodes_mut() {
        n.set_rect(egui::Rect::ZERO);
        if let egui_dock::Node::Leaf(l) = n {
            l.viewport = egui::Rect::ZERO;
        }
    }
    d
}

/// A saved workspace.
#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    pub dock: DockState<Pane>,
}

/// The user's workspaces folder.
pub fn workspaces_dir() -> Option<std::path::PathBuf> {
    crate::extlib::settings_dir("Workspaces")
}

/// The user's workspaces, by name.
pub fn user_workspaces() -> Vec<String> {
    let mut out: Vec<String> = workspaces_dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if p.extension()? != "json" {
                        return None;
                    }
                    Some(p.file_stem()?.to_string_lossy().into_owned())
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

pub fn save_workspace(name: &str, dock: &DockState<Pane>) -> Result<(), String> {
    let dir = workspaces_dir().ok_or("No settings folder.")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&Saved {
        name: name.to_owned(),
        dock: for_saving(dock),
    })
    .map_err(|e| e.to_string())?;
    crate::write_file(dir.join(format!("{name}.json")), json).map_err(|e| e.to_string())
}

pub fn load_workspace(name: &str) -> Option<DockState<Pane>> {
    let p = workspaces_dir()?.join(format!("{name}.json"));
    let s: Saved = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
    Some(s.dock)
}

/// Manage Workspaces' Rename: the file and the name inside it.
pub fn rename_workspace(old: &str, new: &str) -> Result<(), String> {
    let dir = workspaces_dir().ok_or("No settings folder.")?;
    let from = dir.join(format!("{old}.json"));
    let mut s: Saved = serde_json::from_slice(&std::fs::read(&from).map_err(|_| RENAME_FAILED)?)
        .map_err(|_| RENAME_FAILED)?;
    s.name = new.to_owned();
    let json = serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?;
    crate::write_file(dir.join(format!("{new}.json")), json).map_err(|_| RENAME_FAILED)?;
    std::fs::remove_file(from).map_err(|_| RENAME_FAILED.to_owned())
}

/// Legacy 5.5's workspace messages (its `workspace.strings`).
pub const RENAME_FAILED: &str = "Error occurred renaming workspace file.\nThe file may not exist \
                                 or you may not have access rights.";
pub const DELETE_ASK: &str = "Delete layout cannot be undone.\nAre you sure you want to continue?";
pub const EXISTS_ASK: &str = "A workspace with this name already exists.\nDo you want to \
                              overwrite the existing workspace?";

/// A workspace name refused, with legacy 5.5's message: empty, or with a character a file name
/// can't have.
pub fn bad_name(name: &str) -> Option<String> {
    const BAD: &str = "\\/:*?<>|\"";
    if name.trim().is_empty() {
        Some("A workspace name cannot be empty.".into())
    } else if name.chars().any(|c| BAD.contains(c)) {
        Some(format!(
            "A workspace name cannot contain any of the following characters: {BAD}"
        ))
    } else {
        None
    }
}

pub fn delete_workspace(name: &str) -> Result<(), String> {
    let p = workspaces_dir()
        .ok_or("No settings folder.")?
        .join(format!("{name}.json"));
    std::fs::remove_file(p).map_err(|e| e.to_string())
}

/// The arrangement as it was left (`workspace.json` in the settings folder): which
/// workspace, and how its panels were.
pub fn load_current() -> Option<Saved> {
    let p = crate::spelling::config_dir()?.join("workspace.json");
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

pub fn save_current(name: &str, dock: &DockState<Pane>) {
    if let Some(dir) = crate::spelling::config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string(&Saved {
            name: name.to_owned(),
            dock: for_saving(dock),
        }) {
            let _ = crate::write_file(dir.join("workspace.json"), json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in workspace builds with the stage and the panels legacy 5.5 puts in it.
    #[test]
    fn built_ins() {
        for name in BUILT_IN {
            let d = workspace(name, egui::vec2(1440.0, 900.0)).expect(name);
            let tabs: Vec<&Pane> = d.iter_all_tabs().map(|(_, t)| t).collect();
            assert!(tabs.contains(&&Pane::Stage), "{name}");
            assert!(
                tabs.iter().any(|t| t.contains(&Pane::Tools)),
                "{name}: no Tools"
            );
        }
        let e = workspace("Essentials", egui::vec2(1440.0, 900.0)).unwrap();
        assert!(matches!(find(&e, &panel("PROPERTIES")), Found::Tab(_)));
        assert!(matches!(find(&e, &panel("ALIGN")), Found::Icon(_)));
        assert!(matches!(find(&e, &panel("SCENE")), Found::None));
        // A saved arrangement reads back.
        let json = serde_json::to_string(&Saved {
            name: "x".into(),
            dock: for_saving(&e),
        })
        .unwrap();
        let back: Saved = serde_json::from_str(&json).unwrap();
        assert_eq!(back.dock.iter_all_tabs().count(), e.iter_all_tabs().count());
    }
}

#[cfg(test)]
mod undock_tests {
    use super::*;

    /// Workspace names refused with legacy 5.5's messages (its `workspace.strings`).
    #[test]
    fn workspace_names() {
        assert_eq!(
            bad_name("  ").as_deref(),
            Some("A workspace name cannot be empty.")
        );
        assert_eq!(
            bad_name("a/b").as_deref(),
            Some(r#"A workspace name cannot contain any of the following characters: \/:*?<>|""#)
        );
        assert_eq!(bad_name("Animator 2"), None);
    }

    /// A tab dragged beside another group with Ctrl held ends up in a window of its own.
    #[test]
    fn ctrl_drag_floats_a_docked_tab() {
        let mut d = DockState::new(vec![Pane::Timeline, Pane::Output]);
        let before = places(&d);
        // The drag docked Output to the right of the Timeline's group.
        close(&mut d, &Pane::Output);
        d.main_surface_mut()
            .split_right(egui_dock::NodeIndex::root(), 0.5, vec![Pane::Output]);
        float_moved(&mut d, &before, &Pane::Output, egui::pos2(10.0, 10.0));
        let after = places(&d);
        let (_, s, g) = after.iter().find(|(p, _, _)| *p == Pane::Output).unwrap();
        assert!(
            *s != egui_dock::SurfaceIndex::main() && g.len() == 1,
            "{after:?}"
        );
        // Untouched: nothing moves.
        let before = places(&d);
        float_moved(&mut d, &before, &Pane::Timeline, egui::pos2(10.0, 10.0));
        assert_eq!(places(&d).len(), before.len());
    }
}
