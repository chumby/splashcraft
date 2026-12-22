//! Dialogs that change shapes: Optimize, Smooth, Expand Fill, Trace Bitmap, Magic Wand.

use crate::*;

/// A Tools panel entry: its icon, the tool (`None`: not in SplashCraft yet) and its tip.
/// Soften Fill Edges' distance and number of steps ("between 1.00 and 144.00 px", "between 1 and
/// 50").
pub(crate) const SOFTEN_DISTANCE: range_field::Range = range_field::Range {
    min: 1.0,
    max: 144.0,
    decimals: 2,
    unit: "px",
};

pub(crate) const SOFTEN_STEPS: range_field::Range = range_field::Range {
    min: 1.0,
    max: 50.0,
    decimals: 0,
    unit: "",
};

/// Expand Fill's distance ("between 0.05 and 144.00 px").
pub(crate) const EXPAND_DISTANCE: range_field::Range = range_field::Range {
    min: 0.05,
    max: 144.0,
    decimals: 2,
    unit: "px",
};

/// Magic Wand Settings' Threshold ("between 0 and 200").
pub(crate) const WAND_THRESHOLD: range_field::Range = range_field::Range {
    min: 0.0,
    max: 200.0,
    decimals: 0,
    unit: "",
};

/// Soften Fill Edges' typed distance and steps at OK, or legacy 5.5's alert.
pub(crate) fn soften_take(
    ctx: &egui::Context,
    distance: f64,
    steps: u32,
) -> Result<(f64, u32), String> {
    let d = range_field::take(ctx, "soften distance", distance, &SOFTEN_DISTANCE)?;
    let n = range_field::take(ctx, "soften steps", f64::from(steps), &SOFTEN_STEPS)?;
    Ok((d, n.round() as u32))
}

/// Draws a menu's `items` under `prefix` (see [`MENUS`]): plain items as buttons (`checked`
/// ones marked), "A ▸ …" items in submenu A, "-" as separators. Returns the clicked item's
/// full name.
/// The Window ▸ Workspace menu's items (and the switcher's), `current` ticked.
/// Optimize Curves' preview on the stage (see `App::optimize_preview`).
#[derive(Debug, Clone)]
pub(crate) struct OptimizePreview {
    pub(crate) op: ide_command::ShapeOp,
    /// Where History was before it.
    pub(crate) steps: usize,
    pub(crate) selection: Vec<ide_render::ElementRef>,
    pub(crate) parts: Vec<(ide_command::FramePath, ide_geom::select::Part)>,
    /// Curves before and after, counted before the preview.
    pub(crate) totals: (usize, usize),
}

/// Trace Bitmap's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TraceAnswer {
    Preview,
    Ok,
    Cancel,
}

/// Optimize Curves' totals message, legacy 5.5's words.
pub(crate) fn optimize_totals(before: usize, after: usize) -> String {
    let cut = (before.saturating_sub(after) * 100)
        .checked_div(before)
        .unwrap_or(0);
    format!(
        "The original shapes had {before} curves.\n\nThe optimized shape has {after} \
         curves.\n\nThis is a {cut}% reduction."
    )
}

impl App {
    /// Modify ▸ Shape ▸ Advanced Smooth… and Advanced Straighten…, as legacy 5.5's dialogs,
    /// previewed on the stage as Optimize Curves is.
    pub(crate) fn advanced_shape_dialog(&mut self, ctx: &egui::Context) {
        let Some((straighten, strength)) = &mut self.adv_dialog else {
            return;
        };
        let straighten = *straighten;
        let ((below_on, below), (above_on, above)) = &mut self.adv_smooth;
        let preview_on = &mut self.adv_preview_on;
        let mut open = true;
        let (mut ok, mut cancel, mut editing) = (false, false, false);
        let title = if straighten {
            "Advanced Straighten"
        } else {
            "Advanced Smooth"
        };
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                let mut value = |ui: &mut egui::Ui, on: bool, v: &mut f64, max: f64| {
                    let w = egui::DragValue::new(v).range(0.0..=max).max_decimals(0);
                    let r = ui.add_enabled(on, w);
                    editing |= r.dragged() || r.has_focus();
                };
                ui.horizontal_top(|ui| {
                    egui::Grid::new("adv shape").num_columns(2).show(ui, |ui| {
                        if !straighten {
                            ui.checkbox(below_on, "Smooth angle below:");
                            value(ui, *below_on, below, 180.0);
                            ui.end_row();
                            ui.checkbox(above_on, "Smooth angle above:");
                            value(ui, *above_on, above, 180.0);
                            ui.end_row();
                        }
                        ui.label(if straighten {
                            "Straighten strength:"
                        } else {
                            "Smoothing strength:"
                        });
                        value(ui, true, strength, 100.0);
                        ui.end_row();
                    });
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        ok = ui.button("OK").ok_clicked();
                        cancel = ui.button("Cancel").cancel_clicked();
                    });
                });
                ui.checkbox(preview_on, "Preview");
            });
        let op = if straighten {
            ide_command::ShapeOp::AdvancedStraighten {
                strength: *strength,
            }
        } else {
            ide_command::ShapeOp::AdvancedSmooth {
                below: below_on.then_some(*below),
                above: above_on.then_some(*above),
                strength: *strength,
            }
        };
        let preview = *preview_on && *strength > 0.0;
        if ok {
            self.advanced_shape_ok(op);
        } else if cancel || !open {
            self.adv_dialog = None;
            self.optimize_unpreview();
        } else if !editing {
            self.shape_preview(op, preview);
        }
    }

    /// Advanced Smooth's or Straighten's OK with `op`: a preview with these settings is kept,
    /// else the shape changed now.
    pub(crate) fn advanced_shape_ok(&mut self, op: ide_command::ShapeOp) {
        self.adv_dialog = None;
        if self.optimize_preview.take_if(|p| p.op == op).is_some() {
            return;
        }
        self.optimize_unpreview();
        if let Some(s) = &mut self.session
            && let Err(e) = s.modify_shape(op)
        {
            self.status = e;
        }
        self.stage.invalidate();
    }

    /// Optimize Curves' Preview with the dialog's `op`: the stage optimized with it while Preview
    /// is ticked and the strength isn't 0 (a History step "Optimize Curves"), redone when the
    /// strength changes, undone when unticked.
    pub(crate) fn optimize_preview(&mut self, op: ide_command::ShapeOp) {
        let want = self.optimize_preview_on
            && matches!(op, ide_command::ShapeOp::Optimize { strength, .. } if strength > 0.0);
        self.shape_preview(op, want);
    }

    /// The stage with `op` done to the selection while `want`, undone when not, redone when
    /// `op` changes.
    pub(crate) fn shape_preview(&mut self, op: ide_command::ShapeOp, want: bool) {
        if self.optimize_preview.as_ref().map(|p| p.op) == want.then_some(op) {
            return;
        }
        self.optimize_unpreview();
        if !want {
            return;
        }
        let Some(s) = &mut self.session else {
            return;
        };
        let (selection, parts) = (s.selection.clone(), s.parts.clone());
        let steps = s.history.position();
        let done = match op {
            ide_command::ShapeOp::Optimize { .. } => s.optimize_curves(op),
            _ => s.modify_shape(op).map(|()| (0, 0)),
        };
        match done {
            // Also when it changed nothing and made no step: not again in every frame.
            Ok(totals) => {
                self.optimize_preview = Some(OptimizePreview {
                    op,
                    steps,
                    selection,
                    parts,
                    totals,
                });
            }
            Err(e) => self.status = e,
        }
        self.stage.invalidate();
    }

    /// Optimize Curves' OK with `op`: a preview with these settings is kept (its totals those
    /// from before it), else the shape optimized now; the totals message if asked for.
    pub(crate) fn optimize_ok(&mut self, op: ide_command::ShapeOp) {
        self.shape_dialog = None;
        self.last_optimize = op;
        let kept = self
            .optimize_preview
            .take_if(|p| p.op == op)
            .map(|p| p.totals);
        if kept.is_none() {
            self.optimize_unpreview();
        }
        if let Some(s) = &mut self.session {
            let r = match kept {
                Some(t) => Ok(t),
                None => s.optimize_curves(op),
            };
            match r {
                Ok((before, after)) if self.optimize_totals => {
                    s.notice = Some(optimize_totals(before, after));
                }
                Ok(_) => {}
                Err(e) => self.status = e,
            }
        }
        self.stage.invalidate();
    }

    /// Takes Optimize Curves' preview back (an Undo, as legacy 5.5 leaves it to redo), the
    /// selection as it was.
    pub(crate) fn optimize_unpreview(&mut self) {
        let Some(p) = self.optimize_preview.take() else {
            return;
        };
        if let Some(s) = &mut self.session {
            if s.history.position() > p.steps {
                s.undo();
            }
            s.selection = p.selection;
            s.parts = p.parts;
        }
        self.stage.invalidate();
    }

    /// Modify ▸ Shape ▸ Expand Fill / Soften Fill Edges: distance, steps, direction.
    pub(crate) fn shape_op_dialog(&mut self, ctx: &egui::Context) {
        use ide_command::ShapeOp;
        let Some(op) = &mut self.shape_dialog else {
            return;
        };
        // Legacy 5.5's dialog: Optimization Strength, Show totals message, Preview.
        if let ShapeOp::Optimize { strength, .. } = op {
            let mut open = true;
            let (mut ok, mut cancel) = (false, false);
            let mut editing = false;
            let totals = &mut self.optimize_totals;
            let preview_on = &mut self.optimize_preview_on;
            egui::Window::new("Optimize Curves")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show_modal(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label("Optimization Strength:");
                                let r = ui.add(
                                    egui::DragValue::new(strength)
                                        .range(0.0..=100.0)
                                        .max_decimals(0),
                                );
                                // Previewed once the value is set (not while dragging or typing),
                                // as legacy 5.5 on leaving the field.
                                editing = r.dragged() || r.has_focus();
                            });
                            ui.checkbox(totals, "Show totals message");
                            ui.add_space(6.0);
                            ui.checkbox(preview_on, "Preview");
                        });
                        ui.vertical(|ui| {
                            ok = ui.button("OK").ok_clicked();
                            cancel = ui.button("Cancel").cancel_clicked();
                        });
                    });
                });
            let op = *op;
            if ok {
                self.optimize_ok(op);
            } else if cancel || !open {
                self.shape_dialog = None;
                self.optimize_unpreview();
            } else if !editing {
                self.optimize_preview(op);
            }
            return;
        }
        let (title, distance, steps, inset) = match op {
            ShapeOp::Expand { distance, inset } => ("Expand Fill", distance, None, inset),
            ShapeOp::Soften {
                distance,
                steps,
                inset,
            } => ("Soften Fill Edges", distance, Some(steps), inset),
            ShapeOp::Smooth
            | ShapeOp::Straighten
            | ShapeOp::Optimize { .. }
            | ShapeOp::AdvancedSmooth { .. }
            | ShapeOp::AdvancedStraighten { .. } => {
                self.shape_dialog = None;
                return;
            }
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                egui::Grid::new("shape op").num_columns(2).show(ui, |ui| {
                    ui.label("Distance:");
                    // Typed and checked at OK, as legacy 5.5's (Expand Fill's from 0.05 px, Soften
                    // Fill Edges' from 1).
                    let range = if steps.is_some() {
                        &SOFTEN_DISTANCE
                    } else {
                        &EXPAND_DISTANCE
                    };
                    range_field::field(ui, "soften distance", *distance, range, 60.0);
                    ui.end_row();
                    if let Some(steps) = steps.as_deref() {
                        ui.label("Number of steps:");
                        range_field::field(
                            ui,
                            "soften steps",
                            f64::from(*steps),
                            &SOFTEN_STEPS,
                            60.0,
                        );
                        ui.end_row();
                    }
                    ui.label("Direction:");
                    ui.vertical(|ui| {
                        ui.radio_value(inset, false, "Expand");
                        ui.radio_value(inset, true, "Inset");
                    });
                    ui.end_row();
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ok = ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        // Soften Fill Edges: a number out of range brings legacy 5.5's alert, the dialog left open
        // with what was typed.
        if ok && let Some(steps) = steps {
            match soften_take(ctx, *distance, *steps) {
                Ok((d, n)) => (*distance, *steps) = (d, n),
                Err(m) => {
                    self.class_alert = Some((m, false));
                    ok = false;
                }
            }
        } else if ok {
            // Expand Fill.
            match range_field::take(ctx, "soften distance", *distance, &EXPAND_DISTANCE) {
                Ok(d) => *distance = d,
                Err(m) => {
                    self.class_alert = Some((m, false));
                    ok = false;
                }
            }
        }
        if ok || cancel || !open {
            range_field::forget(ctx, "soften distance");
            range_field::forget(ctx, "soften steps");
        }
        if ok {
            let op = *op;
            self.shape_dialog = None;
            match op {
                ShapeOp::Expand { .. } => self.last_expand = op,
                ShapeOp::Soften { .. } => self.last_soften = op,
                ShapeOp::Smooth
                | ShapeOp::Straighten
                | ShapeOp::Optimize { .. }
                | ShapeOp::AdvancedSmooth { .. }
                | ShapeOp::AdvancedStraighten { .. } => {}
            }
            if let Some(s) = &mut self.session
                && let Err(e) = s.modify_shape(op)
            {
                self.status = e;
            }
        } else if cancel || !open {
            self.shape_dialog = None;
        }
    }

    /// Modify ▸ Bitmap ▸ Trace Bitmap…, as legacy 5.5's dialog: Color threshold (100), Minimum area
    /// (8 pixels), Corner threshold and Curve fit (Normal); Preview traces on the stage while the
    /// dialog stays open.
    pub(crate) fn trace_bitmap_dialog(&mut self, ctx: &egui::Context) {
        use ide_geom::trace::{Corners, CurveFit};
        let Some(t) = &mut self.trace_dialog else {
            return;
        };
        let title = |s: &str| {
            let mut c = s.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        };
        let mut open = true;
        let (mut ok, mut cancel, mut preview) = (false, false, false);
        egui::Window::new("Trace Bitmap")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Grid::new("trace bitmap grid")
                        .num_columns(2)
                        .spacing([8.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Color threshold:");
                            ui.add(egui::DragValue::new(&mut t.threshold).range(0..=500));
                            ui.end_row();
                            ui.label("Minimum area:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut t.min_area).range(1..=1000));
                                ui.label("pixels");
                            });
                            ui.end_row();
                            ui.label("Corner threshold:");
                            egui::ComboBox::from_id_salt("trace corners")
                                .selected_text(title(t.corners.name()))
                                .show_ui(ui, |ui| {
                                    for c in Corners::ALL {
                                        ui.selectable_value(&mut t.corners, c, title(c.name()));
                                    }
                                });
                            ui.end_row();
                            ui.label("Curve fit:");
                            egui::ComboBox::from_id_salt("trace curve fit")
                                .selected_text(title(t.curve_fit.name()))
                                .show_ui(ui, |ui| {
                                    for c in CurveFit::ALL {
                                        ui.selectable_value(&mut t.curve_fit, c, title(c.name()));
                                    }
                                });
                            ui.end_row();
                        });
                    ui.vertical(|ui| {
                        ok = ui
                            .add_sized([80.0, 22.0], egui::Button::new("OK"))
                            .ok_clicked();
                        cancel = ui
                            .add_sized([80.0, 22.0], egui::Button::new("Cancel"))
                            .cancel_clicked();
                        preview = ui
                            .add_sized([80.0, 22.0], egui::Button::new("Preview"))
                            .clicked();
                    });
                });
            });
        let settings = *t;
        let answer = if preview {
            Some(TraceAnswer::Preview)
        } else if ok {
            Some(TraceAnswer::Ok)
        } else if cancel || !open {
            Some(TraceAnswer::Cancel)
        } else {
            None
        };
        if let Some(a) = answer {
            self.trace_answer(a, settings);
        }
    }

    /// Trace Bitmap's Preview, OK or Cancel with `settings`. A preview stays on the stage
    /// as a History step: OK with the same settings keeps it; other settings, or Cancel,
    /// take it back (nothing to redo) and restore the selection.
    pub(crate) fn trace_answer(
        &mut self,
        answer: TraceAnswer,
        settings: ide_geom::trace::Settings,
    ) {
        if answer != TraceAnswer::Preview {
            self.trace_dialog = None;
        }
        if answer == TraceAnswer::Ok {
            self.last_trace = settings;
        }
        let Some(s) = &mut self.session else {
            return;
        };
        if let Some((steps, sel, with)) = self.trace_preview.take() {
            if answer != TraceAnswer::Cancel && with == settings {
                if answer == TraceAnswer::Preview {
                    self.trace_preview = Some((steps, sel, with));
                }
                return;
            }
            s.take_back_to(steps);
            s.parts.clear();
            s.selection = sel;
        }
        if answer != TraceAnswer::Cancel {
            let before = (s.history.position(), s.selection.clone());
            match s.trace_bitmap(&settings) {
                Ok(()) if answer == TraceAnswer::Preview => {
                    self.trace_preview = Some((before.0, before.1, settings));
                }
                Ok(()) => {}
                Err(e) => self.status = e,
            }
        }
        self.stage.invalidate();
    }

    /// The Lasso's Magic Wand Settings, as legacy 5.5's dialog: Threshold (0–200, 10) and Smoothing
    /// (Pixels, Rough, Normal, Smooth;
    /// Normal).
    pub(crate) fn magic_wand_dialog(&mut self, ctx: &egui::Context) {
        use ide_geom::wand::Smoothing;
        let Some(s) = &mut self.session else {
            return;
        };
        let Some(w) = &mut s.wand_dialog else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Magic Wand Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Grid::new("magic wand grid")
                        .num_columns(2)
                        .spacing([8.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Threshold:");
                            // Typed, checked at OK.
                            range_field::field(
                                ui,
                                "wand threshold",
                                f64::from(w.threshold),
                                &WAND_THRESHOLD,
                                50.0,
                            );
                            ui.end_row();
                            ui.label("Smoothing:");
                            egui::ComboBox::from_id_salt("wand smoothing")
                                .selected_text(w.smoothing.name())
                                .show_ui(ui, |ui| {
                                    for c in Smoothing::ALL {
                                        ui.selectable_value(&mut w.smoothing, c, c.name());
                                    }
                                });
                            ui.end_row();
                        });
                    ui.vertical(|ui| {
                        ok = ui
                            .add_sized([80.0, 22.0], egui::Button::new("OK"))
                            .ok_clicked();
                        cancel = ui
                            .add_sized([80.0, 22.0], egui::Button::new("Cancel"))
                            .cancel_clicked();
                    });
                });
            });
        let mut alert = None;
        if ok {
            match range_field::take(
                ctx,
                "wand threshold",
                f64::from(w.threshold),
                &WAND_THRESHOLD,
            ) {
                Ok(t) => w.threshold = t.round() as _,
                Err(m) => {
                    alert = Some(m);
                    ok = false;
                }
            }
        }
        if ok || cancel || !open {
            range_field::forget(ctx, "wand threshold");
        }
        if ok {
            s.wand = *w;
            s.wand_dialog = None;
        } else if cancel || !open {
            s.wand_dialog = None;
        }
        if let Some(m) = alert {
            self.class_alert = Some((m, false));
        }
    }
}
