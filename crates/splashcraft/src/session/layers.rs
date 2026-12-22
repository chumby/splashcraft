//! Layers and scenes of the Timeline.

use super::*;

/// Layer commands (Insert ▸ Timeline, the Timeline's layer buttons and menu).
/// A scene edit (Insert ▸ Scene, the Scene panel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneAction {
    Add,
    Duplicate,
    /// The current scene.
    Delete,
    /// Scene `i` and its new name.
    Rename(usize, String),
    /// Move scene `from` before scene `before`.
    Reorder(usize, usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum LayerAction {
    New(ide_command::layers::Kind),
    Delete,
    Duplicate,
    /// Moves the current layer to just above layer `to` (`true`) or below it.
    Move {
        to: usize,
        above: bool,
        /// From a Timeline drag: the pointer right of the child indent (joins a mask or guide
        /// layer, [`ide_command::layers::drop_parent`]); `None` from scripts.
        join: Option<bool>,
    },
    /// Moves the current layer (a folder with its contents) into folder `0`, first in it.
    IntoFolder(usize),
    Set(usize, ide_command::layers::Prop),
    /// One property on several layers, one step (Show All, Lock Others, Hide Others, Show
    /// Masking, Expand/Collapse All Folders).
    SetMany(Vec<usize>, ide_command::layers::Prop),
    /// Show All: every layer shown and unlocked, one step.
    ShowAll,
    /// Option-click on layer `.0`'s eye, lock or outline column (the column of `.1`'s kind; its
    /// value is ignored), as legacy 5.5: with this layer shown and every other one hidden, all are
    /// shown; otherwise this one is shown and the others hidden (and the same for locked and
    /// outlined). One step, named as a click on the column.
    Solo(usize, ide_command::layers::Prop),
    /// A drag along the eye, lock or outline column: these layers get the property, one step named
    /// as legacy 5.5 names it.
    Column(Vec<usize>, ide_command::layers::Prop),
    /// Add Classic Motion Guide: a guide layer above the current one, guiding it.
    MotionGuide,
    /// Layer Properties: these properties of layer `.0`, one step.
    Props(usize, Vec<ide_command::layers::Prop>),
    /// Edit ▸ Timeline ▸ Cut Layers / Copy Layers / Paste Layers (above the current).
    Cut,
    Copy,
    Paste,
}

impl Session {
    /// Runs a layer command as one History step.
    pub fn layer_action(&mut self, a: LayerAction) -> Result<(), String> {
        use ide_command::layers as L;
        let stays = matches!(
            a,
            LayerAction::Set(..)
                | LayerAction::SetMany(..)
                | LayerAction::ShowAll
                | LayerAction::Solo(..)
                | LayerAction::Column(..)
                | LayerAction::Props(..)
        );
        if !stays && !self.leave_group_first() {
            return Ok(());
        }
        let tl = self.current().timeline.clone();
        let cur = self.selected_layer.unwrap_or(0);
        // Delete, Cut/Copy and dragging take every selected layer.
        let many = self.selected_layers();
        let many = if many.is_empty() { vec![cur] } else { many };
        let several = many.len() > 1;
        // Changing layers' properties keeps which are selected.
        let mut new_set: Option<Vec<usize>> = matches!(
            a,
            LayerAction::Set(..)
                | LayerAction::SetMany(..)
                | LayerAction::ShowAll
                | LayerAction::Solo(..)
                | LayerAction::Column(..)
                | LayerAction::Props(..)
        )
        .then(|| many.clone());
        let keeps = new_set.is_some();
        if a == LayerAction::Copy {
            let list = many
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            self.layer_clip = Some((
                L::copy_layers(&self.doc, &tl, &many).map_err(|e| e.to_string())?,
                format!("fl.getDocumentDOM().getTimeline().copyLayers({list});\n"),
            ));
            self.layer_clip_doc = Some(self.clip_doc());
            return Ok(());
        }
        let mut js = if several {
            // The selected layers chosen first; the call without an index takes them.
            let pick = many
                .iter()
                .enumerate()
                .map(|(k, l)| {
                    let add = if k == 0 { "" } else { ", false" };
                    format!("{}.setSelectedLayers({l}{add});\n", crate::jsfl::TL)
                })
                .collect::<String>();
            match &a {
                LayerAction::Delete => Some(format!("{pick}{}.deleteLayer();", crate::jsfl::TL)),
                LayerAction::Cut => Some(format!("{pick}{}.cutLayers();", crate::jsfl::TL)),
                LayerAction::Duplicate => {
                    Some(format!("{pick}{}.duplicateLayers();", crate::jsfl::TL))
                }
                LayerAction::Move { .. } => None,
                _ => crate::jsfl::layer(&a, cur),
            }
        } else {
            crate::jsfl::layer(&a, cur)
        };
        let (label, cmd, now_current) = match a {
            LayerAction::Copy => unreachable!("handled above"),
            LayerAction::Cut => {
                self.layer_clip_doc = Some(self.clip_doc());
                self.layer_clip = Some((
                    L::copy_layers(&self.doc, &tl, &many).map_err(|e| e.to_string())?,
                    String::new(),
                ));
                (
                    "Cut Layers",
                    L::delete_layers(&self.doc, &tl, &many).map_err(|e| e.to_string())?,
                    several.then(|| many[0]),
                )
            }
            LayerAction::Paste => {
                let (clip, copied) = self.layer_clip.clone().ok_or("No layers to paste.")?;
                let (c, at) =
                    L::paste_layers(&self.doc, &tl, cur, &clip).map_err(|e| e.to_string())?;
                js = js.map(|j| format!("{copied}{j}"));
                // All the pasted layers selected, the top one current.
                if clip.len() > 1 {
                    new_set = Some((at..at + clip.len()).collect());
                }
                ("Paste Layers", c, Some(at))
            }
            LayerAction::New(kind) => {
                let (c, at) = L::new_layer(&self.doc, &tl, cur, None, kind, true)
                    .map_err(|e| e.to_string())?;
                let label = if kind == L::Kind::Folder {
                    "New Folder"
                } else {
                    "New Layer"
                };
                (label, c, Some(at))
            }
            // Several: all of them, the layer below them current.
            LayerAction::Delete if several => (
                "Delete Layer",
                L::delete_layers(&self.doc, &tl, &many).map_err(|e| e.to_string())?,
                Some(many[0]),
            ),
            // The layer below takes its place as current (the one above for the bottom layer).
            LayerAction::Delete => (
                "Delete Layer",
                L::delete_layer(&self.doc, &tl, cur).map_err(|e| e.to_string())?,
                Some(cur),
            ),
            LayerAction::Duplicate => {
                // All the selected layers; the copies selected.
                let (c, at) =
                    L::duplicate_layers(&self.doc, &tl, &many).map_err(|e| e.to_string())?;
                let top = at.start;
                if at.len() > 1 {
                    new_set = Some(at.collect());
                }
                ("Duplicate Layers", c, Some(top))
            }
            LayerAction::IntoFolder(f) if several => {
                let (c, at) = L::move_layers_into_folder(&self.doc, &tl, &many, f)
                    .map_err(|e| e.to_string())?;
                let now = many.iter().position(|&m| m == cur).map(|k| at[k]);
                let mut set = at;
                set.sort_unstable();
                new_set = Some(set);
                ("Move Layers", c, now)
            }
            LayerAction::IntoFolder(f) => {
                let (c, at) =
                    L::move_into_folder(&self.doc, &tl, cur, f).map_err(|e| e.to_string())?;
                ("Move Layers", c, Some(at))
            }
            // Several dragged together, in their order, still selected.
            LayerAction::Move { to, above, .. } if several => {
                let (c, at) = L::reorder_layers(&self.doc, &tl, &many, to, above)
                    .map_err(|e| e.to_string())?;
                let now = many.iter().position(|&m| m == cur).map(|k| at[k]);
                let mut set = at;
                set.sort_unstable();
                new_set = Some(set);
                ("Move Layers", c, now)
            }
            LayerAction::Move { to, above, join } => {
                let (c, at) = L::reorder_layer_with(&self.doc, &tl, cur, to, above, join)
                    .map_err(|e| e.to_string())?;
                ("Move Layers", c, Some(at))
            }
            LayerAction::Props(i, props) => {
                let mut d: ide_model::Document = (*self.doc).clone();
                let mut cmds = Vec::new();
                for p in props {
                    let c = L::set_layer(&d, &tl, &[i], &p).map_err(|e| e.to_string())?;
                    ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
                    cmds.push(c);
                }
                ("Layer Properties", ide_command::Command::Batch(cmds), None)
            }
            LayerAction::MotionGuide => {
                let (c, at) =
                    L::add_motion_guide(&self.doc, &tl, cur).map_err(|e| e.to_string())?;
                ("Add Classic Motion Guide", c, Some(at))
            }
            LayerAction::SetMany(which, prop) => (
                match &prop {
                    // Legacy 5.5's History step, opening or closing.
                    L::Prop::Open(_) => "Expand Layer Folder",
                    L::Prop::Visible(_) => "Show/Hide Layer",
                    _ => "Lock/Unlock Layer",
                },
                L::set_layer(&self.doc, &tl, &which, &prop).map_err(|e| e.to_string())?,
                None,
            ),
            LayerAction::ShowAll => {
                let n = self
                    .timeline()
                    .and_then(|t| t.layers.as_ref())
                    .map_or(0, |l| l.items.len());
                let all: Vec<usize> = (0..n).collect();
                let mut d: ide_model::Document = (*self.doc).clone();
                let mut cmds = Vec::new();
                for p in [L::Prop::Visible(true), L::Prop::Locked(false)] {
                    let c = L::set_layer(&d, &tl, &all, &p).map_err(|e| e.to_string())?;
                    ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
                    cmds.push(c);
                }
                ("Show All Layers", ide_command::Command::Batch(cmds), None)
            }
            LayerAction::Column(which, prop) => (
                match &prop {
                    L::Prop::Visible(_) => "Hide Layers",
                    L::Prop::Locked(_) => "Lock Layers",
                    _ => "View Layers as Outlines",
                },
                L::set_layer(&self.doc, &tl, &which, &prop).map_err(|e| e.to_string())?,
                None,
            ),
            LayerAction::Solo(i, prop) => {
                let all: Vec<&ide_model::Layer> = self
                    .timeline()
                    .and_then(|t| t.layers.as_ref())
                    .map(|l| l.iter().collect())
                    .unwrap_or_default();
                let on = |l: &ide_model::Layer| match prop {
                    L::Prop::Visible(_) => l.visible == Some(false),
                    L::Prop::Locked(_) => l.locked == Some(true),
                    _ => l.outline == Some(true),
                };
                // `true`: hidden, locked or outlined.
                let to = |b: bool| match prop {
                    L::Prop::Visible(_) => L::Prop::Visible(!b),
                    L::Prop::Locked(_) => L::Prop::Locked(b),
                    _ => L::Prop::Outline(b),
                };
                let others: Vec<usize> = (0..all.len()).filter(|&j| j != i).collect();
                let label = match prop {
                    L::Prop::Visible(_) => "Hide Layers",
                    L::Prop::Locked(_) => "Lock Layers",
                    _ => "View Layers as Outlines",
                };
                let name = match prop {
                    L::Prop::Visible(_) => "visible",
                    L::Prop::Locked(_) => "locked",
                    _ => "outline",
                };
                let mine = all.get(i).is_some_and(|l| !on(l));
                let solo = mine && others.iter().all(|&j| on(all[j]));
                let wanted: Vec<(usize, bool)> =
                    (0..all.len()).map(|j| (j, !solo && j != i)).collect();
                let value = |b: bool| match prop {
                    L::Prop::Visible(_) => !b,
                    _ => b,
                };
                js = Some(
                    wanted
                        .iter()
                        .map(|&(j, b)| {
                            format!("{}.layers[{j}].{name} = {};", crate::jsfl::TL, value(b))
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                let mut d: ide_model::Document = (*self.doc).clone();
                let mut cmds = Vec::new();
                for b in [false, true] {
                    let which: Vec<usize> =
                        wanted.iter().filter(|w| w.1 == b).map(|w| w.0).collect();
                    if which.is_empty() {
                        continue;
                    }
                    let c = L::set_layer(&d, &tl, &which, &to(b)).map_err(|e| e.to_string())?;
                    ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
                    cmds.push(c);
                }
                (label, ide_command::Command::Batch(cmds), None)
            }
            LayerAction::Set(i, prop) => {
                let label = match &prop {
                    L::Prop::Name(_) => "Layer Name",
                    // Legacy 5.5's undo names for a click on the column, showing or hiding.
                    L::Prop::Visible(_) => "Hide Layers",
                    L::Prop::Locked(_) => "Lock Layers",
                    L::Prop::Outline(_) => "View Layers as Outlines",
                    L::Prop::Color(_) => "Layer Color",
                    L::Prop::Type(_) => "Layer Type",
                    L::Prop::Height(_) => "Layer Height",
                    // Legacy 5.5's History step, opening or closing.
                    L::Prop::Open(_) => "Expand Layer Folder",
                };
                (
                    label,
                    L::set_layer(&self.doc, &tl, &[i], &prop).map_err(|e| e.to_string())?,
                    None,
                )
            }
        };
        self.edit(label, cmd)?;
        self.record(js);
        self.selection.clear();
        self.subsel = None;
        self.gradient_target = None;
        self.frame_sel = None;
        let n = self
            .timeline()
            .and_then(|t| t.layers.as_ref())
            .map_or(0, |l| l.items.len());
        self.selected_layer = Some(match now_current {
            Some(at) => at,
            None => self
                .timeline()
                .and_then(|t| t.layers.as_ref())
                .and_then(|l| l.iter().position(|x| x.current == Some(true)))
                .unwrap_or(cur)
                .min(n.saturating_sub(1)),
        });
        if keeps {
            self.selected_layer = Some(cur);
        }
        if let Some(c) = self.selected_layer {
            self.selected_layer = Some(c.min(n.saturating_sub(1)));
        }
        self.layer_set = new_set.filter(|v| v.len() > 1).zip(self.selected_layer);
        Ok(())
    }

    /// The selected layers, in order: the current one, or several (`layer_set`).
    pub fn selected_layers(&self) -> Vec<usize> {
        match (&self.layer_set, self.selected_layer) {
            (Some((v, c)), Some(cur)) if *c == cur && v.contains(&cur) => v.clone(),
            (_, Some(cur)) => vec![cur],
            _ => Vec::new(),
        }
    }

    /// Shift- or Cmd-click on layer `i`'s name, as legacy 5.5:
    /// Shift selects the range from the current layer, Cmd adds the layer or takes it away
    /// (taking one away makes the next selected below current, else the topmost); the clicked
    /// layer (added) becomes current; their frames and what they hold selected.
    pub fn click_layer_more(&mut self, i: usize, shift: bool) {
        let mut set = self.selected_layers();
        let mut current = i;
        if shift {
            let from = self.selected_layer.unwrap_or(i);
            set = (from.min(i)..=from.max(i)).collect();
        } else if let Some(k) = set.iter().position(|&x| x == i) {
            if set.len() == 1 {
                return;
            }
            set.remove(k);
            current = set.get(k).copied().unwrap_or(set[0]);
        } else {
            set.push(i);
            set.sort_unstable();
        }
        self.selected_layer = Some(current);
        self.layer_set = (set.len() > 1).then(|| (set.clone(), current));
        self.playing = false;
        // Their frames (one rectangle when they are next to each other, else a range each).
        let end = set.iter().map(|&l| self.layer_end(l)).max().unwrap_or(1);
        self.put_frame_ranges(set.iter().map(|&l| (l, 0, end.max(1))).collect());
        let tl = self.current().timeline.clone();
        let f = self.current().frame;
        self.parts.clear();
        self.subsel = None;
        self.ft_many = None;
        self.selection = self
            .renderer
            .selectable(&tl, f)
            .into_iter()
            .filter(|er| set.contains(&er.layer))
            .collect();
    }

    /// Layer `i` current, keeping the other selected layers when it is one of them (a drag
    /// of several).
    pub fn press_layer(&mut self, i: usize) {
        let set = self.selected_layers();
        if set.len() > 1 && set.contains(&i) {
            self.selected_layer = Some(i);
            self.layer_set = Some((set, i));
        } else {
            self.click_layer(i);
        }
    }

    /// Where layer `l`'s last frame ends.
    pub(super) fn layer_end(&self, l: usize) -> u32 {
        self.timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(l))
            .and_then(|l| {
                l.frames
                    .as_ref()?
                    .iter()
                    .map(|fr| fr.index.unwrap_or(0) + fr.duration())
                    .max()
            })
            .unwrap_or(1)
    }

    /// Scene ▸ Add, Duplicate, Delete, Rename, Reorder (Insert ▸ Scene and the Scene panel):
    /// one History step, recorded as its JSFL; the scene current after it is shown.
    pub fn scene_action(&mut self, a: SceneAction) -> Result<(), String> {
        use ide_command::scene;
        let c = self.current_scene();
        let (label, e) = match &a {
            SceneAction::Add => (
                "Add Scene",
                Ok(scene::add(
                    &self.doc,
                    c,
                    None,
                    crate::prefs::behavior().named_anchor,
                )),
            ),
            SceneAction::Duplicate => ("Duplicate Scene", scene::duplicate(&self.doc, c)),
            SceneAction::Delete => ("Delete Scene", scene::delete(&self.doc, c)),
            SceneAction::Rename(i, name) => ("Rename Scene", scene::rename(&self.doc, c, *i, name)),
            SceneAction::Reorder(from, before) => (
                "Reorder Scene",
                scene::reorder(&self.doc, c, *from, *before),
            ),
        };
        let jsfl = crate::jsfl::scene(&a, c);
        let e = e.map_err(|_| match a {
            SceneAction::Delete => "A document needs at least one scene.".to_owned(),
            _ => "The scenes can't be changed that way.".to_owned(),
        })?;
        let rename = matches!(a, SceneAction::Rename(..));
        if self.object_undo() {
            // Not a step: each scene's list follows it (by name, which scenes keep unique).
            let names = self.scene_names();
            self.document_edit(label, e.command)?;
            let now = self.scene_names();
            self.history.retarget(&|t| match t {
                TimelineRef::Scene(i) if !rename => names
                    .get(*i)
                    .and_then(|n| now.iter().position(|x| x == n))
                    .map(TimelineRef::Scene),
                t => Some(t.clone()),
            });
        } else {
            self.edit(label, e.command)?;
            self.record(Some(jsfl));
        }
        self.scene_count = self.doc.scenes().count();
        if !rename {
            self.go_to_scene(e.current);
        }
        Ok(())
    }
}
