//! The Properties panel's settings for the Spray Brush (SYMBOL, BRUSH) and the Deco tool (DRAWING
//! EFFECT, ADVANCED OPTIONS), with legacy 5.5's wording and defaults.

use ide_command::deco::{Layout, SymmetryMode, VINE_SHOWN};

use crate::session::{DecoEffect, Session, Tool};

/// A colour chip for `#RRGGBB`.
fn chip(ui: &mut egui::Ui, color: &mut String) {
    let h = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);
    let mut c = [(h >> 16) as u8, (h >> 8) as u8, h as u8];
    if crate::swatch_popup::rgb_button(ui, &mut c, crate::swatch_popup::PLAIN, None).changed() {
        *color = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    }
}

/// A percentage field for a 1 = 100% value.
fn percent(ui: &mut egui::Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    let mut p = *v * 100.0;
    if ui
        .add(egui::DragValue::new(&mut p).range(range).suffix(" %"))
        .changed()
    {
        *v = p / 100.0;
    }
}

/// "Default shape" with its colour, or a library symbol (Edit…: a menu of the symbols).
/// A Deco slot as legacy 5.5 shows it: (a tick to use it,) its label, its symbol (or ‹no symbol›)
/// with Edit… (the library's symbols), and Default shape with its colour (ticked while there is no
/// symbol; ticking it drops the symbol).
fn slot_row(
    ui: &mut egui::Ui,
    on: Option<&mut bool>,
    label: &str,
    sym: &mut Option<String>,
    color: &mut String,
    symbols: &Library,
) {
    ui.horizontal(|ui| {
        match on {
            Some(on) => {
                ui.checkbox(on, label);
            }
            None => {
                ui.label(label);
            }
        }
        ui.label(sym.as_deref().unwrap_or("‹no symbol›"));
        edit_symbol(ui, label, sym, symbols);
    });
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        let mut default = sym.is_none();
        if ui.checkbox(&mut default, "Default shape").changed() && default {
            *sym = None;
        }
        ui.add_enabled_ui(sym.is_none(), |ui| chip(ui, color));
    });
}

fn symbol_row(
    ui: &mut egui::Ui,
    label: &str,
    sym: Option<&mut Option<String>>,
    color: &mut String,
    symbols: &Library,
) {
    let Some(sym) = sym else {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.label("Default shape");
            chip(ui, color);
        });
        return;
    };
    ui.horizontal(|ui| {
        ui.label(label);
        ui.label(sym.as_deref().unwrap_or("‹no symbol›"));
        edit_symbol(ui, label, sym, symbols);
    });
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        let mut default = sym.is_none();
        if ui.checkbox(&mut default, "Default shape").changed() && default {
            *sym = None;
        }
        ui.add_enabled_ui(sym.is_none(), |ui| chip(ui, color));
    });
}

/// The document's library and fonts, for Select Symbol.
struct Library<'a> {
    doc: &'a ide_model::Document,
    fonts: Option<&'a std::sync::Arc<ide_render::fonts::FontDb>>,
}

/// Edit…: legacy 5.5's Select Symbol, the library's symbols as a tree with a preview of the one
/// picked; OK takes it for the slot (`label`). The dialog is kept in egui's memory while it is
/// open.
fn edit_symbol(ui: &mut egui::Ui, label: &str, sym: &mut Option<String>, lib: &Library) {
    let id = egui::Id::new(("deco select symbol", label));
    if ui.button("Edit...").clicked() {
        let d = crate::SelectSymbol::new(String::new(), lib.doc.clone(), sym.clone());
        ui.data_mut(|m| m.insert_temp(id, d));
    }
    let Some(mut d) = ui.data(|m| m.get_temp::<crate::SelectSymbol>(id)) else {
        return;
    };
    let answer = d.show(ui.ctx(), lib.fonts);
    if answer == Some(true) {
        *sym = d.picked.clone();
    }
    ui.data_mut(|m| match answer {
        Some(_) => m.remove::<crate::SelectSymbol>(id),
        None => {
            m.insert_temp(id, d);
        }
    });
}

/// The settings for the selected tool (Spray Brush or Deco), if it is one.
pub fn show(ui: &mut egui::Ui, s: &mut Session) {
    let tool = s.chosen_tool();
    let symbols = &Library {
        doc: &s.doc,
        fonts: s.renderer.fonts(),
    };
    let d = &mut s.deco;
    match tool {
        Tool::SprayBrush => {
            crate::properties::tool_header(ui, Tool::SprayBrush, "Spray Brush Tool");
            if crate::properties::section(ui, "SYMBOL") {
                symbol_row(
                    ui,
                    "Spray:",
                    Some(&mut d.spray_symbol),
                    &mut d.spray_color,
                    symbols,
                );
                if d.spray_symbol.is_some() {
                    ui.horizontal(|ui| {
                        ui.label("Scale width:");
                        percent(ui, &mut d.spray.scale_x, 0.0..=400.0);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Scale height:");
                        percent(ui, &mut d.spray.scale_y, 0.0..=400.0);
                    });
                    ui.checkbox(&mut d.spray.random_scaling, "Random scaling");
                    ui.checkbox(&mut d.spray.rotate_symbol, "Rotate symbol");
                    ui.checkbox(&mut d.spray.random_rotation, "Random rotation");
                } else {
                    ui.horizontal(|ui| {
                        ui.label("Scale:");
                        percent(ui, &mut d.spray.scale_y, 0.0..=400.0);
                        d.spray.scale_x = d.spray.scale_y;
                    });
                    ui.checkbox(&mut d.spray.random_scaling, "Random scaling");
                }
            }
            if crate::properties::section(ui, "BRUSH") {
                ui.horizontal(|ui| {
                    ui.label("Width:");
                    ui.add(
                        egui::DragValue::new(&mut d.spray.width)
                            .range(0.0..=633.0)
                            .suffix(" px"),
                    );
                    ui.label("Height:");
                    ui.add(
                        egui::DragValue::new(&mut d.spray.height)
                            .range(0.0..=633.0)
                            .suffix(" px"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Brush angle:");
                    ui.add(
                        egui::DragValue::new(&mut d.spray.angle)
                            .range(0.0..=360.0)
                            .suffix(" CW"),
                    );
                });
            }
            ui.add_space(8.0);
        }
        Tool::Deco => {
            crate::properties::tool_header(ui, Tool::Deco, "Deco Tool");
            if !crate::properties::section(ui, "DRAWING EFFECT") {
                return;
            }
            egui::ComboBox::from_id_salt("deco effect")
                .selected_text(d.effect.label())
                .show_ui(ui, |ui| {
                    for (e, l) in DecoEffect::ALL {
                        ui.selectable_value(&mut d.effect, e, l);
                    }
                });
            match d.effect {
                DecoEffect::VineFill => {
                    slot_row(
                        ui,
                        None,
                        "Leaf:",
                        &mut d.vine_symbols[0],
                        &mut d.leaf_color,
                        symbols,
                    );
                    slot_row(
                        ui,
                        None,
                        "Flower:",
                        &mut d.vine_symbols[1],
                        &mut d.flower_color,
                        symbols,
                    );
                    if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                        return;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Branch angle:");
                        ui.add(
                            egui::DragValue::new(&mut d.vine.angle)
                                .range(-180.0..=180.0)
                                .suffix(" CW"),
                        );
                        chip(ui, &mut d.branch_color);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Pattern scale:");
                        percent(ui, &mut d.vine.scale, 50.0..=300.0);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Segment length:");
                        let mut px = d.vine.segment * VINE_SHOWN;
                        if ui
                            .add(
                                egui::DragValue::new(&mut px)
                                    .range(2.0..=21.0)
                                    .suffix(" px"),
                            )
                            .changed()
                        {
                            d.vine.segment = px / VINE_SHOWN;
                        }
                    });
                    ui.separator();
                    let was = d.vine.animate;
                    ui.checkbox(&mut d.vine.animate, "Animate Pattern");
                    if d.vine.animate && !was && d.vine.frame_step == 0 {
                        // Legacy 5.5 makes the step 1 when Animate Pattern is ticked.
                        d.vine.frame_step = 1;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Frame step:");
                        ui.add_enabled(
                            d.vine.animate,
                            egui::DragValue::new(&mut d.vine.frame_step).range(0..=100),
                        );
                    });
                }
                DecoEffect::GridFill => {
                    for (i, c) in d.tile_colors.iter_mut().enumerate() {
                        slot_row(
                            ui,
                            Some(&mut d.grid.tiles[i]),
                            &format!("Tile {}:", i + 1),
                            &mut d.tile_symbols[i],
                            c,
                            symbols,
                        );
                    }
                    if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                        return;
                    }
                    egui::ComboBox::from_id_salt("grid layout")
                        .selected_text(match d.grid.layout {
                            Layout::Tile => "Tile Pattern",
                            Layout::Brick => "Brick Pattern",
                            Layout::Floor => "Floor Pattern",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut d.grid.layout, Layout::Tile, "Tile Pattern");
                            ui.selectable_value(&mut d.grid.layout, Layout::Brick, "Brick Pattern");
                            ui.selectable_value(&mut d.grid.layout, Layout::Floor, "Floor Pattern");
                        });
                    ui.checkbox(&mut d.grid.paint_over_edge, "Paint over edge");
                    ui.checkbox(&mut d.grid.random_order, "Random order");
                    ui.horizontal(|ui| {
                        ui.label("Horizontal spacing:");
                        ui.add(
                            egui::DragValue::new(&mut d.grid.h_spacing)
                                .range(-10.0..=200.0)
                                .suffix(" px"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Vertical spacing:");
                        ui.add(
                            egui::DragValue::new(&mut d.grid.v_spacing)
                                .range(-10.0..=200.0)
                                .suffix(" px"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Pattern scale:");
                        percent(ui, &mut d.grid.scale, 50.0..=300.0);
                    });
                }
                DecoEffect::SymmetryBrush => {
                    slot_row(
                        ui,
                        None,
                        "Module:",
                        &mut d.module_symbol[0],
                        &mut d.module_color,
                        symbols,
                    );
                    if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                        return;
                    }
                    egui::ComboBox::from_id_salt("symmetry mode")
                        .selected_text(match d.symmetry {
                            SymmetryMode::ReflectLine => "Reflect Across Line",
                            SymmetryMode::ReflectPoint => "Reflect Across Point",
                            SymmetryMode::RotateAround => "Rotate Around",
                            SymmetryMode::GridTranslation => "Grid Translation",
                        })
                        .show_ui(ui, |ui| {
                            for (m, l) in [
                                (SymmetryMode::ReflectLine, "Reflect Across Line"),
                                (SymmetryMode::ReflectPoint, "Reflect Across Point"),
                                (SymmetryMode::RotateAround, "Rotate Around"),
                                (SymmetryMode::GridTranslation, "Grid Translation"),
                            ] {
                                ui.selectable_value(&mut d.symmetry, m, l);
                            }
                        });
                    ui.checkbox(&mut d.test_collisions, "Test collisions");
                }
                other => more(ui, d, other, symbols),
            }
            ui.add_space(8.0);
        }
        _ => {}
    }
}

fn px(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(v).range(range).suffix(unit));
    });
}

fn frames(ui: &mut egui::Ui, label: &str, v: &mut u32) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(v).range(1..=10000).suffix(" frames"));
    });
}

fn colour(ui: &mut egui::Ui, label: &str, c: &mut String) {
    ui.horizontal(|ui| {
        ui.label(label);
        chip(ui, c);
    });
}

fn pick(ui: &mut egui::Ui, id: &str, v: &mut usize, items: &[&str]) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(items.get(*v).copied().unwrap_or("").trim())
        .height(320.0)
        .show_ui(ui, |ui| {
            for (i, l) in items.iter().enumerate() {
                ui.selectable_value(v, i, l.trim());
            }
        });
}

/// The settings of the effects after the first three (legacy 5.5's labels and units).
fn more(ui: &mut egui::Ui, d: &mut crate::session::DecoSettings, e: DecoEffect, symbols: &Library) {
    use ide_command::deco2::{FLOWER_TYPES, LINE_STYLES, TREE_STYLES};
    match e {
        DecoEffect::Brush3d => {
            let b = &mut d.brush3d;
            for i in 0..4 {
                slot_row(
                    ui,
                    Some(&mut b.objects[i]),
                    &format!("Object {}:", i + 1),
                    &mut d.object_symbols[i],
                    &mut b.colors[i],
                    symbols,
                );
            }
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            ui.horizontal(|ui| {
                ui.label("Max objects:");
                ui.add(egui::DragValue::new(&mut b.max_objects).range(1..=10000));
            });
            px(ui, "Spray area:", &mut b.area, 1.0..=1000.0, " px");
            ui.checkbox(&mut b.perspective, "Perspective");
            ui.horizontal(|ui| {
                ui.label("Distance scale:");
                percent(ui, &mut b.distance_scale, 1.0..=100.0);
            });
            ui.horizontal(|ui| {
                ui.label("Random scale range:");
                percent(ui, &mut b.scale_range, 0.0..=100.0);
            });
            px(
                ui,
                "Random rotation range:",
                &mut b.rotation_range,
                0.0..=180.0,
                " deg",
            );
        }
        DecoEffect::BuildingBrush => {
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            let names = [
                "Random building",
                "Skyscraper 1",
                "Skyscraper 2",
                "Skyscraper 3",
                "Skyscraper 4",
            ];
            let mut k = d.building.0 as usize;
            pick(ui, "building type", &mut k, &names);
            d.building.0 = k as u32;
            ui.horizontal(|ui| {
                ui.label("Building Size:");
                ui.add(egui::DragValue::new(&mut d.building.1).range(1..=10));
            });
        }
        DecoEffect::DecoratedBrush => {
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            pick(ui, "line style", &mut d.decorated.0, &LINE_STYLES);
            colour(ui, "Pattern color:", &mut d.decorated.1);
            px(ui, "Pattern size:", &mut d.decorated.2, 2.0..=400.0, " px");
            px(ui, "Pattern width:", &mut d.decorated.3, 1.0..=400.0, " px");
        }
        DecoEffect::FireAnimation => {
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            let f = &mut d.fire;
            ui.horizontal(|ui| {
                ui.label("Fire size:");
                percent(ui, &mut f.size, 10.0..=400.0);
            });
            ui.horizontal(|ui| {
                ui.label("Fire speed:");
                percent(ui, &mut f.speed, 10.0..=400.0);
            });
            frames(ui, "Fire duration:", &mut f.duration);
            ui.checkbox(&mut f.end, "End animation");
            colour(ui, "Flame color:", &mut f.color);
            colour(ui, "Flame core color:", &mut f.core);
            ui.horizontal(|ui| {
                ui.label("Fire spark:");
                ui.add(egui::DragValue::new(&mut f.sparks).range(0..=50));
            });
        }
        DecoEffect::FlameBrush => {
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            px(ui, "Flame size:", &mut d.flame.0, 1.0..=50.0, " px");
            colour(ui, "Flame color:", &mut d.flame.1);
        }
        DecoEffect::FlowerBrush => {
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            let f = &mut d.flower;
            pick(ui, "flower type", &mut f.kind, &FLOWER_TYPES);
            colour(ui, "Flower color:", &mut f.flower_color);
            ui.horizontal(|ui| {
                ui.label("Flower size:");
                percent(ui, &mut f.flower_size, 50.0..=200.0);
            });
            colour(ui, "Leaf color:", &mut f.leaf_color);
            ui.horizontal(|ui| {
                ui.label("Leaf size:");
                percent(ui, &mut f.leaf_size, 50.0..=200.0);
            });
            colour(ui, "Fruit color:", &mut f.fruit_color);
            ui.checkbox(&mut f.branch, "Branch");
            colour(ui, "Branch color:", &mut f.branch_color);
        }
        DecoEffect::LightningBrush => {
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            let l = &mut d.lightning;
            colour(ui, "Lightning color:", &mut l.color);
            ui.horizontal(|ui| {
                ui.label("Lightning Scale:");
                percent(ui, &mut l.scale, 10.0..=400.0);
            });
            ui.checkbox(&mut l.animation, "Animation");
            px(ui, "Beam Width:", &mut l.beam, 1.0..=50.0, " px");
            ui.horizontal(|ui| {
                ui.label("Complexity:");
                percent(ui, &mut l.complexity, 10.0..=200.0);
            });
        }
        DecoEffect::ParticleSystem => {
            let p = &mut d.particles;
            for i in 0..2 {
                slot_row(
                    ui,
                    Some(&mut p.particles[i]),
                    &format!("Particle {}:", i + 1),
                    &mut d.particle_symbols[i],
                    &mut p.colors[i],
                    symbols,
                );
            }
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            frames(ui, "Total Length:", &mut p.total);
            frames(ui, "Particle generation:", &mut p.generation);
            ui.horizontal(|ui| {
                ui.label("Rate per frame:");
                ui.add(egui::DragValue::new(&mut p.rate).range(1..=100));
            });
            frames(ui, "Life span:", &mut p.life);
            px(ui, "Initial speed:", &mut p.speed, 0.0..=200.0, " px");
            ui.horizontal(|ui| {
                ui.label("Initial size:");
                percent(ui, &mut p.size, 1.0..=1000.0);
            });
            px(
                ui,
                "Min initial direction:",
                &mut p.min_dir,
                -180.0..=180.0,
                " deg",
            );
            px(
                ui,
                "Max initial direction:",
                &mut p.max_dir,
                -180.0..=180.0,
                " deg",
            );
            px(ui, "Gravity:", &mut p.gravity, -100.0..=100.0, " px");
            px(
                ui,
                "Rotation rate:",
                &mut p.rotation,
                -360.0..=360.0,
                " deg",
            );
        }
        DecoEffect::SmokeAnimation => {
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            let m = &mut d.smoke;
            px(ui, "Smoke size:", &mut m.size, 1.0..=400.0, " px");
            ui.horizontal(|ui| {
                ui.label("Smoke speed:");
                percent(ui, &mut m.speed, 10.0..=400.0);
            });
            frames(ui, "Smoke duration:", &mut m.duration);
            ui.checkbox(&mut m.end, "End animation");
            colour(ui, "Smoke color:", &mut m.color);
            colour(ui, "Background color:", &mut m.background);
        }
        _ => {
            if !crate::properties::section(ui, "ADVANCED OPTIONS") {
                return;
            }
            let t = &mut d.tree;
            pick(ui, "tree style", &mut t.style, &TREE_STYLES);
            ui.horizontal(|ui| {
                ui.label("Tree scale:");
                percent(ui, &mut t.scale, 50.0..=200.0);
            });
            colour(ui, "Branch color:", &mut t.branch_color);
            colour(ui, "Leaf color:", &mut t.leaf_color);
            colour(ui, "Flower/Fruit color:", &mut t.flower_color);
        }
    }
}
