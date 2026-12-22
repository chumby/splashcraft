//! Edit ▸ Customize Tools Panel…: which tools each of the Tools panel's slots holds. The slots are
//! legacy 5.5's (a fixed number, in its sections); a slot's tools share one button and its flyout,
//! the first being its face until another is picked. Kept in the settings folder's
//! `tools-panel.json` (none: legacy 5.5's layout).
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::path::PathBuf;

use crate::{TOOL_SECTIONS, ToolEntry, icons};

/// Each slot's tools by name ("Pen Tool"), in the panel's order.
pub type Layout = Vec<Vec<String>>;

/// A tool's name without its key ("Pen Tool (P)" → "Pen Tool").
pub fn name(e: &ToolEntry) -> &'static str {
    e.tip.rsplit_once(" (").map_or(e.tip, |(n, _)| n)
}

/// Every tool, once each, in the panel's order.
pub fn all() -> impl Iterator<Item = &'static ToolEntry> {
    TOOL_SECTIONS
        .iter()
        .flat_map(|s| s.iter())
        .flat_map(|g| g.iter())
}

/// A tool's Tools panel icon.
pub fn icon_of(t: crate::session::Tool) -> Option<icons::Icon> {
    all().find(|e| e.tool == t).map(|e| e.icon)
}

pub fn by_name(n: &str) -> Option<&'static ToolEntry> {
    all().find(|e| name(e) == n)
}

/// Legacy 5.5's layout.
pub fn default_layout() -> Layout {
    TOOL_SECTIONS
        .iter()
        .flat_map(|s| s.iter())
        .map(|g| g.iter().map(|e| name(e).to_owned()).collect())
        .collect()
}

/// How many slots each section has.
pub fn section_sizes() -> Vec<usize> {
    TOOL_SECTIONS.iter().map(|s| s.len()).collect()
}

fn path() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("tools-panel.json"))
}

/// The saved layout, if it fits the slots (else legacy 5.5's).
pub fn load() -> Layout {
    let slots = default_layout().len();
    path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Layout>(&b).ok())
        .filter(|l| l.len() == slots)
        .unwrap_or_else(default_layout)
}

pub fn save(l: &Layout) -> Result<(), String> {
    let p = path().ok_or("no settings folder")?;
    if *l == default_layout() {
        let _ = std::fs::remove_file(p);
        return Ok(());
    }
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(l).map_err(|e| e.to_string())?;
    crate::write_file(p, json).map_err(|e| e.to_string())
}

/// The layout as the panel draws it: sections of slots of tools (unknown names dropped).
pub fn resolve(l: &Layout) -> Vec<Vec<Vec<&'static ToolEntry>>> {
    let mut slots = l
        .iter()
        .map(|s| s.iter().filter_map(|n| by_name(n)).collect::<Vec<_>>());
    section_sizes()
        .into_iter()
        .map(|n| slots.by_ref().take(n).collect())
        .collect()
}

/// A tool's icon, 16 points, before its name.
fn small_icon(ui: &mut egui::Ui, icon: icons::Icon) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
    icons::paint(ui.painter(), r, icon, true);
}

/// The dialog.
#[derive(Debug)]
pub struct Dialog {
    pub layout: Layout,
    pub slot: usize,
    /// The Available tools list's selection.
    pub available: Option<&'static str>,
    /// The Current selection list's selection.
    pub current: Option<usize>,
}

/// What the dialog did this frame.
pub enum Outcome {
    Open,
    Cancel,
    Apply(Layout),
}

impl Dialog {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            slot: 0,
            available: None,
            current: None,
        }
    }

    /// Add: the chosen available tool joins the slot (once).
    pub fn add(&mut self) {
        if let Some(n) = self.available
            && let Some(s) = self.layout.get_mut(self.slot)
            && !s.iter().any(|x| x == n)
        {
            s.push(n.to_owned());
            self.current = Some(s.len() - 1);
        }
    }

    /// Remove: the chosen tool leaves the slot.
    pub fn remove(&mut self) {
        if let Some(i) = self.current
            && let Some(s) = self.layout.get_mut(self.slot)
            && i < s.len()
        {
            s.remove(i);
            self.current = None;
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let mut out = Outcome::Open;
        let mut open = true;
        egui::Window::new("Customize Tools Panel")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // The slots: each one's first tool, in the panel's sections.
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(1.0, 1.0);
                        let mut k = 0;
                        for (si, n) in section_sizes().into_iter().enumerate() {
                            if si > 0 {
                                ui.add_space(6.0);
                            }
                            for _ in 0..n {
                                let face = self.layout[k].first().and_then(|t| by_name(t));
                                let on = k == self.slot;
                                let r = match face {
                                    Some(e) => icons::button(ui, e.icon, on, true, false),
                                    None => ui.add_sized(
                                        [26.0, 24.0],
                                        egui::Button::new("").selected(on),
                                    ),
                                };
                                let tip = self.layout[k].join(", ");
                                if r.on_hover_text(tip).clicked() {
                                    self.slot = k;
                                    self.current = None;
                                }
                                k += 1;
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label("Available tools:");
                        let mut tools: Vec<&ToolEntry> = all().collect();
                        tools.sort_by_key(|e| name(e).to_lowercase());
                        egui::ScrollArea::vertical()
                            .id_salt("available tools")
                            .max_height(380.0)
                            .min_scrolled_width(230.0)
                            .show(ui, |ui| {
                                for e in tools {
                                    let on = self.available == Some(name(e));
                                    ui.horizontal(|ui| {
                                        small_icon(ui, e.icon);
                                        if ui.selectable_label(on, e.tip).clicked() {
                                            self.available = Some(name(e));
                                        }
                                    });
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        ui.add_space(60.0);
                        if ui
                            .add_enabled(self.available.is_some(), egui::Button::new(">> Add >>"))
                            .clicked()
                        {
                            self.add();
                        }
                        ui.add_space(20.0);
                        if ui
                            .add_enabled(self.current.is_some(), egui::Button::new("<< Remove <<"))
                            .clicked()
                        {
                            self.remove();
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label("Current selection:");
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_min_size(egui::vec2(220.0, 380.0));
                            let slot = self.layout[self.slot].clone();
                            for (i, n) in slot.iter().enumerate() {
                                let Some(e) = by_name(n) else { continue };
                                ui.horizontal(|ui| {
                                    small_icon(ui, e.icon);
                                    if ui
                                        .selectable_label(self.current == Some(i), e.tip)
                                        .clicked()
                                    {
                                        self.current = Some(i);
                                    }
                                });
                            }
                        });
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Restore Default").clicked() {
                        self.layout = default_layout();
                        self.current = None;
                    }
                    ui.add_space(ui.available_width() - 110.0);
                    if ui.button("Cancel").cancel_clicked() {
                        out = Outcome::Cancel;
                    }
                    if ui.button("OK").ok_clicked() {
                        out = Outcome::Apply(self.layout.clone());
                    }
                });
            });
        if !open {
            out = Outcome::Cancel;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_is_the_panels() {
        let l = default_layout();
        assert_eq!(l.iter().map(Vec::len).sum::<usize>(), all().count());
        let pen = l.iter().find(|s| s[0] == "Pen Tool").unwrap();
        assert_eq!(pen.len(), 4, "{pen:?}");
        let r = resolve(&l);
        assert_eq!(r.len(), TOOL_SECTIONS.len());
    }

    #[test]
    fn add_and_remove_a_tool() {
        let mut d = Dialog::new(default_layout());
        let line = d.layout.iter().position(|s| s[0] == "Line Tool").unwrap();
        d.slot = line;
        d.available = Some("Pencil Tool");
        d.add();
        d.add();
        assert_eq!(d.layout[line], ["Line Tool", "Pencil Tool"]);
        d.current = Some(0);
        d.remove();
        assert_eq!(d.layout[line], ["Pencil Tool"]);
        let r = resolve(&d.layout);
        let flat: Vec<&str> = r
            .iter()
            .flatten()
            .filter_map(|s| s.first())
            .map(|e| name(e))
            .collect();
        assert!(flat.contains(&"Pencil Tool"));
    }
}
