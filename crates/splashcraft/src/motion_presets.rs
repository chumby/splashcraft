//! The Motion Presets panel (Window ▸ Motion Presets): legacy 5.5's Default Presets and the user's
//! Custom Presets, a preview of the selected one (the SWF beside its file, played and looping as
//! legacy 5.5 plays it; SplashCraft's own presets, which have none, a box following the motion;
//! otherwise "Preview not available"), Apply to the selected instance (as
//! `fl.presetPanel.applyPreset`), Save the selected tween's motion as a preset, and Remove a custom
//! one.
//!
//! The default presets are legacy 5.5's when the settings folder's `Motion Presets` has them (a
//! user with legacy 5.5 can copy the `.xml` files from its `Common/Configuration/Motion Presets`),
//! otherwise SplashCraft's own (`builtin_presets`); custom presets are saved in `Motion
//! Presets/Custom Presets` there.

use crate::modal::DialogButton as _;
use std::path::{Path, PathBuf};

use ide_player::TestPlayer;

/// A preset: its name, whether it is the user's, the folder it is in under its root
/// The presets and the folders (default or custom, path) the panel lists.
type Listing = (Vec<Preset>, Vec<(bool, String)>);

/// ("" or "Sub/Folder"), its file.
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    pub custom: bool,
    pub folder: String,
    pub path: PathBuf,
}

impl Preset {
    /// Its JSFL path ("Default Presets/fly-in-left", "Custom Presets/Mine/bounce").
    pub fn jsfl_path(&self) -> String {
        let root = if self.custom {
            "Custom Presets"
        } else {
            "Default Presets"
        };
        if self.folder.is_empty() {
            format!("{root}/{}", self.name)
        } else {
            format!("{root}/{}/{}", self.folder, self.name)
        }
    }

    pub fn read(&self) -> Result<ide_xfl::xml::Element, String> {
        let b = read_bytes(&self.path)?;
        ide_xfl::xml::parse(&b).map_err(|e| e.to_string())
    }
}

/// The path a built-in preset is listed with.
const BUILTIN: &str = "builtin:";

/// A preset file's bytes (a built-in one's XML).
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    if let Some(name) = path.to_str().and_then(|s| s.strip_prefix(BUILTIN)) {
        return ide_command::builtin_presets::get(name)
            .map(String::into_bytes)
            .ok_or_else(|| format!("{name}: no such preset"));
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

/// The settings folder's Motion Presets.
pub fn dir() -> Option<PathBuf> {
    std::env::var_os("SPLASHCRAFT_MOTION_PRESETS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::extlib::settings_dir("Motion Presets"))
}

/// The presets in `d` and its subfolders (`folder` the path to it under its root), and
/// the subfolders themselves (with `custom`, their paths under the root).
fn list(d: &Path, custom: bool, folder: &str, folders: &mut Vec<(bool, String)>) -> Vec<Preset> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    let mut out = Vec::new();
    for p in entries {
        let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        if p.is_dir() {
            // The defaults' own "Custom Presets" is the other root.
            if !custom && folder.is_empty() && stem == "Custom Presets" {
                continue;
            }
            let sub = if folder.is_empty() {
                stem.clone()
            } else {
                format!("{folder}/{stem}")
            };
            folders.push((custom, sub.clone()));
            out.extend(list(&p, custom, &sub, folders));
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")) {
            out.push(Preset {
                name: stem,
                custom,
                folder: folder.to_owned(),
                path: p,
            });
        }
    }
    out
}

/// The default presets, then the custom ones, and the folders under both roots.
pub fn all() -> (Vec<Preset>, Vec<(bool, String)>) {
    let mut folders = Vec::new();
    let mut v = dir().map_or_else(Vec::new, |d| list(&d, false, "", &mut folders));
    if v.is_empty() {
        folders.clear();
        v = ide_command::builtin_presets::all()
            .into_iter()
            .map(|(name, _)| Preset {
                name: name.to_owned(),
                custom: false,
                folder: String::new(),
                path: PathBuf::from(format!("{BUILTIN}{name}")),
            })
            .collect();
    }
    if let Some(d) = dir() {
        v.extend(list(&d.join("Custom Presets"), true, "", &mut folders));
    }
    (v, folders)
}

/// The Custom Presets folder (`sub` under it).
pub fn custom_dir(sub: &str) -> Option<PathBuf> {
    let d = dir()?.join("Custom Presets");
    Some(if sub.is_empty() { d } else { d.join(sub) })
}

/// Saves `motion` (a tween's `<motionObjectXML>` or `<AnimationCore>`) as custom preset `name`, its
/// `<names>` naming it as legacy 5.5's do.
pub fn save(name: &str, motion: &ide_xfl::xml::Element) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\', ':']) {
        return Err("A preset needs a name without slashes.".into());
    }
    let d = dir()
        .ok_or("No settings folder for presets.")?
        .join("Custom Presets");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let mut core = if motion.name == "AnimationCore" {
        motion.clone()
    } else {
        motion
            .elements()
            .find(|e| e.name == "AnimationCore")
            .cloned()
            .ok_or("No motion to save.")?
    };
    fn rename(e: &mut ide_xfl::xml::Element, name: &str) {
        for c in e.children.iter_mut() {
            if let ide_xfl::xml::Node::Element(x) = c {
                if x.name == "name" {
                    match x.attrs.iter_mut().find(|(k, _)| k == "value") {
                        Some((_, v)) => *v = name.to_owned(),
                        None => x.attrs.push(("value".into(), name.to_owned())),
                    }
                } else {
                    rename(x, name);
                }
            }
        }
    }
    rename(&mut core, name);
    let p = d.join(format!("{name}.xml"));
    let bytes = ide_xfl::xml::XmlDoc::new(core).to_bytes();
    crate::write_file(&p, bytes).map_err(|e| e.to_string())?;
    Ok(p)
}

/// What the panel asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum PresetAct {
    /// Apply at current location: the motion starts where the instance is.
    Apply(Preset),
    /// End at current location: the instance moved back so the motion ends where it is.
    ApplyAtEnd(Preset),
    /// Save the selected tween's motion as a custom preset of this name.
    Save(String),
    /// Import…: a preset file into this custom folder (`""` its root).
    Import(String),
    /// Export…: the preset to a file.
    Export(Preset),
}

/// Legacy 5.5's panel menu (MENU 244).
const OPTIONS: &[&str] = &[
    "Import…",
    "Export…",
    "Rename…",
    "New Folder…",
    "Remove",
    "Save…",
    "-",
    "Apply at current location",
    "End at current location",
];

/// A preset's right-click menu (legacy 5.5's MENU 245).
const ROW_MENU: &[&str] = &[
    "Export…",
    "Rename…",
    "Remove",
    "-",
    "Apply at current location",
    "End at current location",
];

/// The preview's player: the SWF it plays and the movie.
struct Preview {
    swf: PathBuf,
    view: Option<crate::test_movie::PlayerView<ide_player::RufflePlayer>>,
}

#[derive(Default)]
pub struct PresetsPanel {
    preview: Option<Preview>,
    /// Whether the selection has a motion tween (Save…) and an instance (Apply).
    can: (bool, bool),
    presets: Option<Listing>,
    selected: Option<String>,
    /// A custom folder selected (its path under Custom Presets).
    folder: Option<String>,
    naming: Option<String>,
    /// Rename…: the file or folder and the name typed.
    renaming: Option<(PathBuf, String)>,
    /// A folder just made by New Folder (its path under Custom Presets) and the name typed
    /// in its row, and whether the field has had the focus.
    new_folder: Option<(String, String, bool)>,
    /// Remove asked for: legacy 5.5's alert is showing.
    remove_ask: bool,
    note: Option<String>,
    /// The search box's text, and whether it had any last frame (cleared: the selection's folder is
    /// opened).
    search: String,
    searched: bool,
}

impl PresetsPanel {
    /// Reads the presets again (after one is saved or removed).
    pub fn reload(&mut self) {
        self.presets = None;
    }

    pub fn note(&mut self, text: impl Into<String>) {
        self.note = Some(text.into());
    }

    /// The preview's movie for `swf` (none: stopped), started when it changes.
    fn preview(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        rs: Option<&eframe::egui_wgpu::RenderState>,
        swf: Option<PathBuf>,
    ) -> bool {
        if self.preview.as_ref().map(|p| &p.swf) != swf.as_ref() {
            if let (Some(mut old), Some(rs)) = (self.preview.take(), rs)
                && let Some(v) = &mut old.view
            {
                v.close(rs);
            }
            self.preview = None;
            let (Some(swf), Some(rs)) = (swf, rs) else {
                return false;
            };
            let ppp = ui.ctx().pixels_per_point();
            let size = rect.size().max(egui::vec2(16.0, 16.0)) * ppp;
            let view = std::fs::read(&swf)
                .ok()
                .and_then(|b| {
                    ide_player::RufflePlayer::new(
                        &crate::test_movie::gpu(rs),
                        &b,
                        &swf.file_name().unwrap_or_default().to_string_lossy(),
                        swf.parent(),
                        None,
                        (size.x as u32, size.y as u32),
                        f64::from(ppp),
                    )
                    .ok()
                })
                .map(crate::test_movie::PlayerView::new);
            self.preview = Some(Preview { swf, view });
        }
        let (
            Some(rs),
            Some(Preview {
                view: Some(view), ..
            }),
        ) = (rs, &mut self.preview)
        else {
            return false;
        };
        // Played as it is (looping, letterboxed in the preview).
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            view.show(ui, rs, true);
        });
        let next = view.player.time_to_next_tick();
        let _ = view.player.take_output();
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(next.min(1.0)));
        true
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        rs: Option<&eframe::egui_wgpu::RenderState>,
        has_tween: bool,
        has_instance: bool,
    ) -> Option<PresetAct> {
        let (presets, folders) = self.presets.get_or_insert_with(all).clone();
        let mut out = None;
        let sel = presets
            .iter()
            .find(|p| Some(p.jsfl_path()) == self.selected)
            .cloned();
        let custom_sel = sel.as_ref().is_some_and(|p| p.custom);
        self.can = (has_tween, has_instance);
        let here = self
            .folder
            .clone()
            .or_else(|| sel.as_ref().filter(|p| p.custom).map(|p| p.folder.clone()))
            .unwrap_or_default();
        // The search: as the Library's, folders too, listed flat.
        let what = self.search.trim().to_owned();
        let searching = !what.is_empty();
        if self.searched && !searching {
            self.reveal(ui.ctx(), sel.as_ref());
        }
        self.searched = searching;
        // The preview: the SWF beside the preset's file (legacy 5.5's), else for SplashCraft's own
        // presets a box following the motion, looping.
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 110.0),
            egui::Sense::hover(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, crate::theme::gray(250));
        let swf = sel
            .as_ref()
            .map(|p| p.path.with_extension("swf"))
            .filter(|p| p.is_file());
        let builtin = sel
            .as_ref()
            .is_some_and(|p| p.path.to_string_lossy().starts_with(BUILTIN));
        if self.preview(ui, rect, rs, swf) {
        } else if let Some(m) = sel
            .as_ref()
            .filter(|_| builtin)
            .and_then(|p| p.read().ok())
            .and_then(|x| ide_tween::motion::parse(&x))
        {
            let dur = m.duration.max(1.0);
            let pts: Vec<(f64, f64)> = (0..dur as u32).map(|k| m.offset(f64::from(k))).collect();
            let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for &(x, y) in &pts {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
            let box_half = 20.0;
            let span = (x1 - x0 + 2.0 * box_half)
                .max(y1 - y0 + 2.0 * box_half)
                .max(1.0);
            let k = f64::from(rect.height().min(rect.width()) - 10.0) / span;
            let cx = f64::from(rect.center().x) - (x0 + x1) / 2.0 * k;
            let cy = f64::from(rect.center().y) - (y0 + y1) / 2.0 * k;
            let at = |x: f64, y: f64| egui::pos2((cx + x * k) as f32, (cy + y * k) as f32);
            let path: Vec<egui::Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
            if path.len() > 1 {
                painter.add(egui::Shape::line(
                    path,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0x2a, 0x9d, 0x3a)),
                ));
            }
            let t = (ui.input(|i| i.time) * 24.0) % dur;
            let mx = m.matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], (0.0, 0.0), t.floor());
            let alpha = m.color(t.floor()).map_or(1.0, |c| c[3].clamp(0.0, 1.0));
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| {
                let (x, y) = (a * box_half, b * box_half);
                at(mx[0] * x + mx[2] * y + mx[4], mx[1] * x + mx[3] * y + mx[5])
            });
            painter.add(egui::Shape::convex_polygon(
                corners.to_vec(),
                egui::Color32::from_rgba_unmultiplied(0x30, 0x60, 0xc0, (alpha * 255.0) as u8),
                egui::Stroke::NONE,
            ));
            ui.ctx().request_repaint();
        } else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Preview not available",
                egui::FontId::proportional(11.0),
                egui::Color32::GRAY,
            );
        }
        // Below the preview: the count and the search (legacy 5.5's order).
        ui.horizontal(|ui| {
            ui.label(if searching {
                let n = presets
                    .iter()
                    .filter(|p| crate::library::matches_search(&p.name, &what))
                    .count()
                    + folders
                        .iter()
                        .filter(|(_, f)| crate::library::matches_search(f, &what))
                        .count()
                    + ["Default Presets", "Custom Presets"]
                        .iter()
                        .filter(|f| crate::library::matches_search(f, &what))
                        .count();
                crate::library::found_label(n)
            } else {
                // The presets and every folder, the two roots too ("32 items").
                crate::library::count_label(presets.len() + folders.len() + 2)
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::icons::menu_button(ui, crate::icons::Icon::PanelMenu, "Panel menu", |ui| {
                    if let Some(l) = self.menu(ui, OPTIONS, sel.as_ref(), custom_sel) {
                        out = self.act(ui.ctx(), l, sel.as_ref(), &here);
                    }
                });
                if !self.search.is_empty() && ui.small_button("×").on_hover_text("Clear").clicked()
                {
                    self.search.clear();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(ui.available_width() - 24.0)
                        .hint_text("🔍"),
                )
                .on_hover_text("Search");
            });
        });
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 60.0)
            .show(ui, |ui| {
                if presets.is_empty() {
                    ui.weak(
                        "No presets found. Copy legacy 5.5's Motion Presets (.xml) into \
                         the settings folder's \"Motion Presets\".",
                    );
                }
                if searching {
                    self.found(ui, &presets, &folders, &what, &mut out);
                    return;
                }
                for (custom, title) in [(false, "Default Presets"), (true, "Custom Presets")] {
                    egui::collapsing_header::CollapsingState::load_with_default_open(
                        ui.ctx(),
                        root_id(custom),
                        // Default Presets starts closed.
                        custom,
                    )
                    .show_header(ui, |ui| ui.label(title))
                    .body(|ui| {
                        self.folder_body(ui, &presets, &folders, custom, "", &mut out);
                    });
                }
            });
        ui.separator();
        self.remove_alert(ui.ctx(), sel.as_ref());
        if let Some(name) = &mut self.naming {
            let mut done = None;
            ui.horizontal(|ui| {
                ui.label("Preset name");
                ui.text_edit_singleline(name);
                if ui.button("OK").ok_clicked() {
                    done = Some(true);
                }
                if ui.button("Cancel").cancel_clicked() {
                    done = Some(false);
                }
            });
            if let Some(ok) = done {
                if ok {
                    out = Some(PresetAct::Save(name.clone()));
                }
                self.naming = None;
            }
        }
        // Rename… and New Folder…: the name typed in place.
        if let Some((path, name)) = &mut self.renaming {
            let mut done = None;
            ui.horizontal(|ui| {
                ui.label("Rename to");
                ui.text_edit_singleline(name);
                if ui.button("OK").ok_clicked() {
                    done = Some(true);
                }
                if ui.button("Cancel").cancel_clicked() {
                    done = Some(false);
                }
            });
            if let Some(ok) = done {
                let (path, name) = (path.clone(), name.trim().to_owned());
                self.renaming = None;
                if ok && !name.is_empty() && !name.contains(['/', '\\', ':']) {
                    let to = if path.is_dir() {
                        path.with_file_name(&name)
                    } else {
                        path.with_file_name(format!("{name}.xml"))
                    };
                    match std::fs::rename(&path, &to) {
                        Ok(()) => {
                            self.selected = None;
                            self.folder = None;
                            self.reload();
                        }
                        Err(e) => self.note = Some(e.to_string()),
                    }
                }
            }
        }
        // Legacy 5.5's buttons: Save selection as preset, New Folder (not while searching), Delete;
        // Apply on the right.
        ui.horizontal(|ui| {
            use crate::icons::{Icon, small_button};
            if small_button(ui, Icon::NewSymbol, false, has_tween)
                .on_hover_text("Save selection as preset")
                .clicked()
                && has_tween
            {
                self.naming = Some(String::new());
            }
            if small_button(ui, Icon::NewFolder, false, !searching)
                .on_hover_text("New folder")
                .clicked()
                && !searching
            {
                self.make_folder(ui.ctx(), &here);
            }
            let removable = custom_sel || self.folder.is_some();
            if small_button(ui, Icon::Trash, false, removable)
                .on_hover_text("Remove item")
                .clicked()
                && removable
            {
                self.remove_ask = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(sel.is_some() && has_instance, egui::Button::new("Apply"))
                    .on_hover_text("Apply preset to selection")
                    .clicked()
                    && let Some(p) = sel.clone()
                {
                    out = Some(PresetAct::Apply(p));
                }
            });
        });
        if let Some(n) = &self.note {
            ui.weak(n.as_str());
        }
        out
    }

    /// The search's matches, folders and presets by name, without their folders.
    fn found(
        &mut self,
        ui: &mut egui::Ui,
        presets: &[Preset],
        folders: &[(bool, String)],
        what: &str,
        out: &mut Option<PresetAct>,
    ) {
        use crate::library::matches_search;
        enum Row<'a> {
            Folder(bool, String),
            Preset(&'a Preset),
        }
        let mut rows: Vec<(String, Row)> = [(false, "Default Presets"), (true, "Custom Presets")]
            .into_iter()
            .filter(|(_, f)| matches_search(f, what))
            .map(|(c, f)| (f.to_lowercase(), Row::Folder(c, String::new())))
            .chain(
                folders
                    .iter()
                    .filter(|(_, f)| matches_search(f, what))
                    .map(|(c, f)| {
                        let leaf = f.rsplit('/').next().unwrap_or(f).to_lowercase();
                        (leaf, Row::Folder(*c, f.clone()))
                    }),
            )
            .chain(
                presets
                    .iter()
                    .filter(|p| matches_search(&p.name, what))
                    .map(|p| (p.name.to_lowercase(), Row::Preset(p))),
            )
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        for (_, row) in rows {
            match row {
                Row::Folder(custom, f) => {
                    let leaf = match f.rsplit('/').next() {
                        Some(l) if !f.is_empty() => l.to_owned(),
                        _ if custom => "Custom Presets".into(),
                        _ => "Default Presets".into(),
                    };
                    let on = custom && !f.is_empty() && self.folder.as_deref() == Some(f.as_str());
                    let r = ui
                        .horizontal(|ui| {
                            crate::icons::glyph(ui, crate::icons::Icon::LibFolder, "Folder");
                            ui.selectable_label(on, leaf)
                        })
                        .inner;
                    if r.clicked() && custom && !f.is_empty() {
                        self.folder = Some(f);
                        self.selected = None;
                    }
                }
                Row::Preset(p) => self.preset_row(ui, p, out),
            }
        }
    }

    /// `items` as a menu, each enabled as legacy 5.5 enables it; the one clicked.
    fn menu(
        &self,
        ui: &mut egui::Ui,
        items: &[&'static str],
        sel: Option<&Preset>,
        custom_sel: bool,
    ) -> Option<&'static str> {
        let (has_tween, has_instance) = self.can;
        let mut picked = None;
        for l in items {
            if *l == "-" {
                ui.separator();
                continue;
            }
            let enabled = match *l {
                "Export…" => sel.is_some(),
                "Rename…" | "Remove" => custom_sel || self.folder.is_some(),
                "Save…" => has_tween,
                "Apply at current location" | "End at current location" => {
                    sel.is_some() && has_instance
                }
                _ => true,
            };
            if ui.add_enabled(enabled, egui::Button::new(*l)).clicked() {
                ui.close();
                picked = Some(*l);
            }
        }
        picked
    }

    /// What menu item `l` does with the preset `sel` (or the selected folder); `here` the
    /// custom folder Import… puts a file in.
    fn act(
        &mut self,
        ctx: &egui::Context,
        l: &str,
        sel: Option<&Preset>,
        here: &str,
    ) -> Option<PresetAct> {
        let ctx = ctx.clone();
        match l {
            "Import…" => return Some(PresetAct::Import(here.to_owned())),
            "Export…" => return sel.cloned().map(PresetAct::Export),
            "Rename…" => {
                let target = match (&self.folder, sel) {
                    (Some(f), _) => custom_dir(f),
                    (None, Some(p)) => Some(p.path.clone()),
                    _ => None,
                };
                if let Some(t) = target {
                    let name = t
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.renaming = Some((t, name));
                }
            }
            "New Folder…" => self.make_folder(&ctx, here),
            "Remove" => self.remove_ask = true,
            "Save…" => self.naming = Some(String::new()),
            "Apply at current location" => return sel.cloned().map(PresetAct::Apply),
            "End at current location" => return sel.cloned().map(PresetAct::ApplyAtEnd),
            _ => {}
        }
        None
    }

    /// A preset's row: click selects it, double-click applies it, right-click selects it and opens
    /// legacy 5.5's row menu (MENU 245).
    fn preset_row(&mut self, ui: &mut egui::Ui, p: &Preset, out: &mut Option<PresetAct>) {
        let on = Some(p.jsfl_path()) == self.selected;
        let r = ui.selectable_label(on, &p.name);
        if r.clicked() || r.secondary_clicked() {
            self.selected = Some(p.jsfl_path());
            self.folder = None;
        }
        if r.double_clicked() {
            *out = Some(PresetAct::Apply(p.clone()));
        }
        let mut picked = None;
        r.context_menu(|ui| {
            picked = self.menu(ui, ROW_MENU, Some(p), p.custom);
        });
        if let Some(l) = picked {
            self.folder = None;
            *out = self.act(ui.ctx(), l, Some(p), &p.folder).or(out.take());
        }
    }

    /// The search cleared: the selected preset's folders opened (as legacy 5.5 does).
    fn reveal(&self, ctx: &egui::Context, sel: Option<&Preset>) {
        let (custom, folder) = match (sel, &self.folder) {
            (Some(p), _) => (p.custom, p.folder.clone()),
            (None, Some(f)) => (true, f.rsplit_once('/').map_or("", |(p, _)| p).to_owned()),
            _ => return,
        };
        let open = |id| {
            let mut st =
                egui::collapsing_header::CollapsingState::load_with_default_open(ctx, id, false);
            st.set_open(true);
            st.store(ctx);
        };
        open(root_id(custom));
        let mut at = String::new();
        for part in folder.split('/').filter(|p| !p.is_empty()) {
            if !at.is_empty() {
                at.push('/');
            }
            at.push_str(part);
            open(egui::Id::new(("preset-folder", custom, at.as_str())));
        }
    }

    /// New Folder: legacy 5.5 makes "untitled folder N" (the lowest N from 1 not taken) in the
    /// custom folder `here` at once, selects it and has its name edited in its row.
    fn make_folder(&mut self, ctx: &egui::Context, here: &str) {
        let Some(dir) = custom_dir(here) else {
            self.note = Some("No settings folder for presets.".into());
            return;
        };
        let name = untitled_folder(&dir);
        if let Err(e) = std::fs::create_dir_all(dir.join(&name)) {
            self.note = Some(e.to_string());
            return;
        }
        let rel = if here.is_empty() {
            name.clone()
        } else {
            format!("{here}/{name}")
        };
        self.folder = Some(rel.clone());
        self.selected = None;
        self.search.clear();
        self.reveal(ctx, None);
        self.new_folder = Some((rel, name, false));
        self.reload();
    }

    /// The new folder's name field: Enter or clicking away renames it, Escape keeps the name it was
    /// made with (as legacy 5.5's do).
    fn name_new_folder(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let Some((rel, name, focused)) = &mut self.new_folder else {
            return ui.label("");
        };
        let mut out = egui::TextEdit::singleline(name)
            .desired_width(140.0)
            .show(ui);
        let r = out.response.response.clone();
        if !*focused {
            // The name selected, so typing replaces it.
            r.request_focus();
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(name.chars().count()),
            );
            out.state.cursor.set_char_range(Some(all));
            out.state.store(ui.ctx(), r.id);
            *focused = true;
            return r;
        }
        if r.lost_focus() {
            crate::modal::take_keys(ui.ctx());
            let keep = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let (rel, name) = (rel.clone(), name.trim().to_owned());
            self.new_folder = None;
            let leaf = rel.rsplit('/').next().unwrap_or(&rel);
            if !keep && !name.is_empty() && name != leaf && !name.contains(['/', '\\', ':']) {
                let to = match rel.rsplit_once('/') {
                    Some((p, _)) => format!("{p}/{name}"),
                    None => name.clone(),
                };
                match (custom_dir(&rel), custom_dir(&to)) {
                    (Some(a), Some(b)) if !b.exists() => match std::fs::rename(a, b) {
                        Ok(()) => {
                            self.folder = Some(to);
                            self.reload();
                        }
                        Err(e) => self.note = Some(e.to_string()),
                    },
                    _ => self.note = Some(format!("\"{name}\" already exists.")),
                }
            }
        }
        r
    }

    /// Remove's alert: Delete (the default, Enter) removes the selection, Cancel (Escape) keeps it.
    fn remove_alert(&mut self, ctx: &egui::Context, sel: Option<&Preset>) {
        if !self.remove_ask {
            return;
        }
        let mut done = None;
        crate::modal::alert(ctx, "preset-remove", |ui| {
            ui.set_max_width(440.0);
            ui.label(REMOVE_ASK);
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Delete").ok_clicked() {
                    done = Some(true);
                }
                if ui.button("Cancel").cancel_clicked() {
                    done = Some(false);
                }
            });
        });
        if let Some(yes) = done {
            self.remove_ask = false;
            if yes {
                self.remove(sel);
            }
        }
    }

    /// Remove: the selected custom preset, or the selected custom folder with what's in it.
    fn remove(&mut self, sel: Option<&Preset>) {
        let r = match (&self.folder, sel) {
            (Some(f), _) => match custom_dir(f) {
                Some(d) => std::fs::remove_dir_all(d),
                None => return,
            },
            (None, Some(p)) if p.custom => std::fs::remove_file(&p.path),
            _ => return,
        };
        match r {
            Ok(()) => {
                self.selected = None;
                self.folder = None;
                self.reload();
            }
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    /// A folder's subfolders (collapsing, a custom one selectable) and presets.
    fn folder_body(
        &mut self,
        ui: &mut egui::Ui,
        presets: &[Preset],
        folders: &[(bool, String)],
        custom: bool,
        at: &str,
        out: &mut Option<PresetAct>,
    ) {
        let parent = |f: &str| f.rsplit_once('/').map_or("", |(p, _)| p).to_owned();
        for (_, f) in folders
            .iter()
            .filter(|(c, f)| *c == custom && parent(f) == at)
        {
            let leaf = f.rsplit('/').next().unwrap_or(f);
            let id = egui::Id::new(("preset-folder", custom, f.as_str()));
            let (_, head, _) = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                false,
            )
            .show_header(ui, |ui| {
                if custom && self.new_folder.as_ref().is_some_and(|n| &n.0 == f) {
                    self.name_new_folder(ui)
                } else {
                    ui.selectable_label(custom && self.folder.as_deref() == Some(f.as_str()), leaf)
                }
            })
            .body(|ui| self.folder_body(ui, presets, folders, custom, f, out));
            if head.inner.clicked() && custom {
                self.folder = Some(f.clone());
                self.selected = None;
            }
        }
        for p in presets
            .iter()
            .filter(|p| p.custom == custom && p.folder == at)
        {
            self.preset_row(ui, p, out);
        }
    }
}

/// Legacy 5.5's Remove alert.
const REMOVE_ASK: &str = "Do you want to delete the selected items? The selected item will be \
     removed not only from the panel but also from your computer. This action cannot be undone.";

/// The name legacy 5.5 gives a new preset folder in `dir`: "untitled folder 1", else the lowest
/// number not taken.
fn untitled_folder(dir: &Path) -> String {
    (1..)
        .map(|k| format!("untitled folder {k}"))
        .find(|n| !dir.join(n).exists())
        .unwrap()
}

/// The collapsing state's id of Default Presets (`custom` false) or Custom Presets.
fn root_id(custom: bool) -> egui::Id {
    egui::Id::new(("preset-root", custom))
}
