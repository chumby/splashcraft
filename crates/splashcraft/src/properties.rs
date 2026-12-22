//! The Properties panel: the document, the current layer's keyframe (label and tween settings,
//! editable) or the selection. A library item selected in the Library adds nothing: legacy 5.5
//! keeps showing the document.

use crate::modal::{DialogButton as _, ShowModal as _};
use crate::new_document::unit_field;
use egui::Color32;

use crate::session::Session;

fn row(ui: &mut egui::Ui, label: &str, value: impl Into<egui::WidgetText>) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [90.0, 16.0],
            egui::Label::new(egui::RichText::new(label).weak()),
        );
        // Cut to the panel's width (a long value would widen the panel past the window).
        ui.add(egui::Label::new(value).truncate());
    });
}

/// Shows the panel. Returns a move of the selection (from editing X or Y).
/// What the Properties panel asks the app to do.
pub enum Act {
    /// Move the selection by (dx, dy) pixels.
    Nudge(f64, f64),
    /// Swap…: the Swap Symbol dialog.
    Swap,
    /// A bitmap's Swap…: the Swap Bitmap dialog.
    SwapBitmap,
    /// A video's Swap…: the Swap Video dialog.
    SwapVideo,
    /// A bitmap's Edit…: Edit with… on its library bitmap.
    EditBitmap,
    /// PUBLISH's Publish Settings… button.
    PublishSettings,
    /// Script's wrench: the ActionScript settings.
    ScriptSettings,
    /// Size's wrench: Modify ▸ Document.
    DocumentSettings,
    /// Class's pencil: the document class's file, or a new one.
    EditDocumentClass,
    /// The Class field typed: the document class, `""` for none.
    SetDocumentClass(String),
    /// SWF HISTORY's Log: the history in the Output panel.
    SwfLog,
    /// CUE POINTS ▸ Import ActionScript Cue Points: the file dialog.
    ImportCuePoints,
    /// CUE POINTS ▸ Export Cue Points: the file dialog, then this text.
    ExportCuePoints(String),
    /// The Content Path dialog's folder button: the file dialog for a video.
    BrowseContentPath,
    /// The header's Actionscript panel button: the Actions panel shown.
    ShowActions,
    /// A compiled clip's "Bindings and Schema panel" button: the Component Inspector.
    ComponentInspector,
    /// CHARACTER ▸ Embed…: Font Embedding.
    FontEmbedding,
    /// Several things' W or H typed: scaled by (kx, ky) about their top left.
    Resize(f64, f64),
    /// The feature alert closed (with Publish Settings… when `publish`): warning 10 back on.
    FeatureAlert { publish: bool },
}

fn feature_alert_id() -> egui::Id {
    egui::Id::new("feature alert")
}

/// Whether the target player has feature `f`.
pub(crate) fn supports(s: &Session, f: ide_command::publish_settings::Feature) -> bool {
    ide_command::publish_settings::supports(s.doc.publish_settings.as_ref(), f)
}

/// Whether a control for feature `f` is enabled: the target player has it, or Preferences ▸
/// Warnings has feature control warnings off.
pub(crate) fn feature_enabled(s: &Session, f: ide_command::publish_settings::Feature) -> bool {
    supports(s, f) || !crate::prefs::behavior().warns(crate::prefs::WARN_FEATURES)
}

/// Legacy 5.5's alert for picking a setting the target player lacks: the choice is dropped.
pub(crate) fn feature_alert(
    ctx: &egui::Context,
    s: &Session,
    f: ide_command::publish_settings::Feature,
) {
    let text = ide_command::publish_settings::unsupported_text(s.doc.publish_settings.as_ref(), f);
    ctx.data_mut(|d| d.insert_temp(feature_alert_id(), text));
}

/// The alert while it is open: Publish Settings… and OK.
fn show_feature_alert(ctx: &egui::Context) -> Option<Act> {
    let text: String = ctx.data(|d| d.get_temp(feature_alert_id()))?;
    let mut answer = None;
    crate::modal::alert(ctx, feature_alert_id().with("modal"), |ui| {
        ui.set_max_width(420.0);
        ui.label(&text);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Publish Settings...").clicked() {
                answer = Some(true);
            }
            if ui.button("OK").only_clicked() {
                answer = Some(false);
            }
        });
    });
    let publish = answer?;
    ctx.data_mut(|d| d.remove::<String>(feature_alert_id()));
    Some(Act::FeatureAlert { publish })
}

/// The header's round Actionscript panel button (instances, frames), right-aligned on the header
/// line.
/// A tool's header: its Tools panel icon and name.
pub fn tool_header(ui: &mut egui::Ui, tool: crate::session::Tool, title: &str) {
    let icon = crate::tools_custom::icon_of(tool).unwrap_or(crate::icons::Icon::Settings);
    kind_header(ui, icon, |ui| {
        ui.add_space(4.0);
        ui.label(title);
    });
}

/// Legacy 5.5's inspector header: the kind's icon in a box at the left, `right` beside it (an
/// instance's name and behaviour, else the kind's name), then a line.
pub fn kind_header<R>(
    ui: &mut egui::Ui,
    icon: crate::icons::Icon,
    right: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let r = ui
        .horizontal(|ui| {
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, 2.0, crate::theme::gray(250));
            p.rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.0, crate::theme::gray(170)),
                egui::StrokeKind::Inside,
            );
            crate::icons::paint(p, rect.shrink(8.0), icon, true);
            ui.add_space(10.0);
            ui.vertical(right).inner
        })
        .inner;
    ui.separator();
    r
}

fn actions_button(ui: &mut egui::Ui) -> bool {
    // One row high: beside a header's icon it must leave room for the row under it.
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.small_button("↗")
                .on_hover_text("Actionscript panel")
                .clicked()
        },
    )
    .inner
}

/// The Mixed inspector (several selected things): POSITION AND SIZE round them all; when every one
/// is a symbol instance, the behaviour menu (blank unless they share one), "Instance of: ---" with
/// Swap… greyed, the Actionscript panel button, then COLOR EFFECT, DISPLAY and FILTERS acting on
/// all of them. Primitives and drawing objects alone keep FILL AND STROKE.
fn mixed(ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
    use ide_model::PageElement as E;
    let els: Vec<E> = s
        .selection
        .iter()
        .filter_map(|er| ide_command::motion::posed(&s.doc, &s.path(*er), s.edit_at()))
        .collect();
    let instances: Vec<&ide_model::SymbolInstance> = els
        .iter()
        .filter_map(|e| match e {
            E::SymbolInstance(i) if !i.is_compiled_clip() => Some(i),
            _ => None,
        })
        .collect();
    let all_instances = s.parts.is_empty() && instances.len() == els.len() && !els.is_empty();
    let mut act = None;
    // Instances alone show the behaviour menu beside the icon, the Actionscript button above it;
    // else "Mixed".
    let kinds: Vec<String> = instances
        .iter()
        .map(|i| i.symbol_type.clone().unwrap_or_else(|| "movie clip".into()))
        .collect();
    let shared = kinds
        .first()
        .filter(|f| kinds.iter().all(|k| k == *f))
        .cloned();
    let mut b = shared.clone().unwrap_or_default();
    kind_header(ui, crate::icons::Icon::KindMixed, |ui| {
        if all_instances {
            if actions_button(ui) {
                act = Some(Act::ShowActions);
            }
            egui::ComboBox::from_id_salt("mixed behavior")
                .selected_text(shared.as_deref().map_or("", behavior_label))
                .show_ui(ui, |ui| {
                    for t in ["movie clip", "button", "graphic"] {
                        ui.selectable_value(&mut b, t.to_owned(), behavior_label(t));
                    }
                })
                .response
                .on_hover_text("Instance behavior");
        } else {
            ui.add_space(4.0);
            ui.label("Mixed");
        }
    });
    if all_instances && !b.is_empty() && Some(&b) != shared.as_ref() {
        report(s.set_instance(ide_command::symbol::InstanceProp::Behavior(b)));
    }
    if all_instances {
        ui.horizontal(|ui| {
            label(ui, "Instance of:");
            ui.label("---");
            ui.add_enabled(false, egui::Button::new("Swap..."));
        });
    }
    if let Some(a) = position_and_size(ui, s, s.mixed_bounds(), None) {
        act = act.or(Some(a));
    }
    if all_instances {
        let first = instances[0].clone();
        color_effect(ui, s, &first);
        crate::filters_ui::show(ui, s, &E::SymbolInstance(first));
    } else if els.iter().all(|e| {
        matches!(e, E::Primitive(_))
            || matches!(e, E::Shape(sh) if sh.is_drawing_object == Some(true))
    }) {
        fill_stroke(ui, s);
    }
    act
}

/// POSITION AND SIZE for raw shape parts and several things: their bounds without strokes; X and Y
/// move them ("Move"), W and H scale them about their top left, both ways when locked. `parts`: raw
/// shape parts alone, scaled in place ("Scale").
fn position_and_size(
    ui: &mut egui::Ui,
    s: &mut Session,
    bounds: Option<(f64, f64, f64, f64)>,
    parts: Option<()>,
) -> Option<Act> {
    let (x0, y0, x1, y1) = bounds?;
    if !section(ui, "POSITION AND SIZE") {
        return None;
    }
    let units = s.doc.dom.ruler_units();
    let mut act = None;
    let (mut x, mut y) = (x0, y0);
    ui.horizontal(|ui| {
        ui.add_sized(
            [20.0, 16.0],
            egui::Label::new(egui::RichText::new("X").weak()),
        );
        let rx = ui
            .add(unit_field(units, &mut x))
            .on_hover_text("Selection X position");
        ui.add_sized(
            [20.0, 16.0],
            egui::Label::new(egui::RichText::new("Y").weak()),
        );
        let ry = ui
            .add(unit_field(units, &mut y))
            .on_hover_text("Selection Y position");
        if (rx.changed() || ry.changed()) && (x != x0 || y != y0) {
            act = Some(Act::Nudge(x - x0, y - y0));
        }
    });
    let (w0, h0) = (x1 - x0, y1 - y0);
    let (mut w, mut h) = (w0, h0);
    let lock_id = egui::Id::new("properties wh lock");
    let mut locked = ui
        .ctx()
        .data_mut(|d| *d.get_persisted_mut_or_default::<bool>(lock_id));
    let mut k = None;
    ui.horizontal(|ui| {
        let icon = if locked {
            crate::icons::Icon::ConstrainOn
        } else {
            crate::icons::Icon::ConstrainOff
        };
        if crate::icons::small_button(ui, icon, false, true)
            .on_hover_text("Lock width and height values together")
            .clicked()
        {
            locked = !locked;
            ui.ctx().data_mut(|d| d.insert_persisted(lock_id, locked));
        }
        ui.add_sized(
            [20.0, 16.0],
            egui::Label::new(egui::RichText::new("W").weak()),
        );
        let rw = ui
            .add(unit_field(units, &mut w).range(1.0..=f64::MAX))
            .on_hover_text("Selection width");
        ui.add_sized(
            [20.0, 16.0],
            egui::Label::new(egui::RichText::new("H").weak()),
        );
        let rh = ui
            .add(unit_field(units, &mut h).range(1.0..=f64::MAX))
            .on_hover_text("Selection height");
        if rw.changed() && w != w0 && w0 > 0.0 {
            let kx = w / w0;
            k = Some(if locked { (kx, kx) } else { (kx, 1.0) });
        } else if rh.changed() && h != h0 && h0 > 0.0 {
            let ky = h / h0;
            k = Some(if locked { (ky, ky) } else { (1.0, ky) });
        }
    });
    if let Some((kx, ky)) = k {
        if parts.is_some() {
            report(s.scale_parts(kx, ky, (x0, y0)));
        } else {
            act = Some(Act::Resize(kx, ky));
        }
    }
    act
}

pub fn show(ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
    let act = show_panel(ui, s);
    show_feature_alert(ui.ctx()).or(act)
}

fn show_panel(ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
    // No panel menu of its own: legacy 5.5's (MENU 110, Show Asian Options and Show Right-to-Left
    // Options) is there only for TLF text, which SplashCraft doesn't have; with Classic Text (or
    // nothing) selected it holds just Help, Close and Close Group, the tab menu's.
    crate::deco_ui::show(ui, s);
    polystar_dialog(ui.ctx(), s);
    // A drawing tool's sections stand in for the Document's (legacy 5.5).
    let mut tool_shown = false;
    {
        use crate::session::Tool as T;
        // The Rectangle and Oval tools have the primitive tools' options too, their own (legacy
        // 5.5's Properties panel).
        // The drawing tools with nothing selected: the tool's name, its FILL AND STROKE (the
        // toolbar's; what the tool doesn't use greyed) and SMOOTHING for the Pencil and Brush, as
        // legacy 5.5 shows them.
        let tool = match s.chosen_tool() {
            T::Line => Some(("Line Tool", false, true)),
            T::Pencil => Some(("Pencil Tool", false, true)),
            T::Pen => Some(("Pen Tool", false, true)),
            T::InkBottle => Some(("Ink Bottle Tool", false, true)),
            T::Brush => Some(("Brush Tool", true, false)),
            T::PaintBucket => Some(("Paint Bucket Tool", true, false)),
            T::RectanglePrimitive => Some(("Rectangle Primitive Tool", true, true)),
            T::OvalPrimitive => Some(("Oval Primitive Tool", true, true)),
            T::Rectangle => Some(("Rectangle Tool", true, true)),
            T::Oval => Some(("Oval Tool", true, true)),
            T::PolyStar => Some(("PolyStar Tool", true, true)),
            _ => None,
        };
        // An extensible tool with a shape inspector (`toolObj.setPI("shape")`): FILL AND
        // STROKE, a control hidden or disabled by the script greyed.
        let ext = s.tool_pi.as_ref().filter(|c| {
            matches!(s.chosen_tool(), T::Extensible(_))
                && c.pi == "shape"
                && !(c.pi_hidden.iter().any(|x| x == "fill")
                    && c.pi_hidden.iter().any(|x| x == "stroke"))
        });
        let ext_on = |control: &str| {
            ext.is_some_and(|c| {
                !c.pi_hidden.iter().any(|x| x == control)
                    && !c.pi_disabled.iter().any(|x| x == control)
            })
        };
        let tool = tool.or(ext.map(|_| ("", ext_on("fill"), ext_on("stroke"))));
        let nothing = s.selection.is_empty() && s.parts.is_empty() && s.text_edit.is_none();
        if let Some((title, fill_on, stroke_on)) = tool
            && nothing
        {
            if !title.is_empty() {
                tool_header(ui, s.chosen_tool(), title);
            }
            tool_shown = true;
            let (fill, stroke) = (s.fill.clone(), s.stroke.clone());
            let (f, k) = fill_stroke_ui(ui, s, &fill, &stroke, true, fill_on, stroke_on);
            use ide_command::restyle::Change;
            match f {
                Change::Set(p) => s.fill = Some(p),
                Change::Clear => s.fill = None,
                Change::Keep => {}
            }
            match k {
                Change::Set(p) => s.set_stroke(Some(p)),
                Change::Clear => s.set_stroke(None),
                Change::Keep => {}
            }
            if matches!(s.chosen_tool(), T::Pencil | T::Brush) && section(ui, "SMOOTHING") {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [90.0, 16.0],
                        egui::Label::new(egui::RichText::new("Smoothing").weak()),
                    );
                    ui.add(egui::DragValue::new(&mut s.smoothing).range(0.0..=100.0))
                        .on_hover_text("Stroke smoothness");
                });
            }
            ui.add_space(8.0);
            // The PolyStar's TOOL SETTINGS ▸ Options....
            if s.chosen_tool() == T::PolyStar && crate::tool_settings::section(ui) {
                open_polystar_dialog(ui.ctx(), s);
            }
        }
        let title = match s.chosen_tool() {
            T::RectanglePrimitive => Some("Rectangle Primitive Tool"),
            T::OvalPrimitive => Some("Oval Primitive Tool"),
            T::Rectangle => Some("Rectangle Tool"),
            T::Oval => Some("Oval Tool"),
            _ => None,
        };
        if let Some(title) = title {
            let oval = matches!(s.chosen_tool(), T::OvalPrimitive | T::Oval);
            if !nothing {
                tool_header(ui, s.chosen_tool(), title);
            }
            let mut o = *s.tool_shape_options();
            if primitive_options(ui, &mut o, oval) {
                *s.tool_shape_options_mut() = o;
            }
            ui.add_space(8.0);
        }
    }
    // Frames picked in the Timeline: the Frame inspector, though the click selected the keyframe's
    // contents too (legacy 5.5).
    if s.frame_picked() && s.text_edit.is_none() && s.selected_bone.is_none() {
        if tool_shown {
            return None;
        }
        if one_frame_armature(s) {
            return document(ui, s);
        }
        frame_props(ui, s);
        let id = egui::Id::new("frame actions");
        if ui.ctx().data_mut(|d| d.remove_temp::<bool>(id)).is_some() {
            return Some(Act::ShowActions);
        }
        return None;
    }
    // Text alone: with other things selected legacy 5.5 shows the Mixed inspector only.
    let text_selected = !s.selection.is_empty()
        && s.parts.is_empty()
        && s.selection.iter().all(|er| {
            matches!(
                ide_command::element(&s.doc, &s.path(*er)),
                Some(ide_model::PageElement::Text(_))
            )
        });
    if s.chosen_tool() == crate::session::Tool::Text || s.text_edit.is_some() || text_selected {
        let act = text_props(ui, s, text_selected);
        ui.add_space(8.0);
        if ui
            .ctx()
            .data_mut(|d| d.remove_temp::<bool>(egui::Id::new("text embed")))
            .is_some()
        {
            return Some(Act::FontEmbedding);
        }
        // A text field's filters come last; its position and size were drawn under the header.
        if text_selected {
            if let [er] = s.selection[..]
                && let Some(el) = ide_command::element(&s.doc, &s.path(er)).cloned()
            {
                crate::filters_ui::show(ui, s, &el);
            }
            return act;
        }
        // The Text tool with nothing selected, or text being typed: the text settings alone, as
        // legacy 5.5, not the Document's.
        if s.selection.is_empty() && s.parts.is_empty() && s.selected_bone.is_none() {
            return act;
        }
    }
    if s.selected_bone.is_some() {
        bone(ui, s);
        return None;
    }
    if let Some(m) = selection(ui, s) {
        return Some(m);
    }
    if !s.selection.is_empty() {
        return None;
    }
    // Parts of a raw shape (lines, fills): legacy 5.5's Shape properties, POSITION AND SIZE, FILL
    // AND STROKE.
    if !s.parts.is_empty() {
        kind_header(ui, crate::icons::Icon::KindShape, |ui| {
            ui.add_space(4.0);
            ui.label("Shape");
        });
        let act = position_and_size(ui, s, s.parts_bounds(), Some(()));
        fill_stroke(ui, s);
        return act;
    }
    if tool_shown {
        return None;
    }
    // Frames selected in the Timeline: legacy 5.5's Frame inspector in place of the Document's.
    // A motion path selected on its own: the Motion Tween inspector (legacy 5.5).
    if (s.frame_sel.is_none() && s.selected_path().is_none()) || one_frame_armature(s) {
        return document(ui, s);
    }
    frame_props(ui, s);
    let id = egui::Id::new("frame actions");
    if ui.ctx().data_mut(|d| d.remove_temp::<bool>(id)).is_some() {
        return Some(Act::ShowActions);
    }
    None
}

/// A frame of a one-frame armature span picked in the Timeline: legacy 5.5 shows the Document
/// inspector there, not IK Armature.
fn one_frame_armature(s: &Session) -> bool {
    if s.frame_sel.is_none() {
        return false;
    }
    let Some(layer) = s
        .timeline()
        .zip(s.selected_layer)
        .and_then(|(tl, li)| tl.layers.iter().flat_map(|l| l.iter()).nth(li))
    else {
        return false;
    };
    // The span: the layer's frames (an armature layer holds one span of pose keyframes).
    let frames: Vec<_> = layer.frames.iter().flat_map(|l| l.iter()).collect();
    let start = frames.iter().map(|fr| fr.index.unwrap_or(0)).min();
    let end = frames
        .iter()
        .map(|fr| fr.index.unwrap_or(0) + fr.duration())
        .max();
    ide_command::ik::is_armature(layer) && matches!((start, end), (Some(a), Some(b)) if b == a + 1)
}

/// The Frame inspector for the selected frame's keyframe on the current layer, as legacy 5.5's:
/// LABEL, TWEENING for a tweened keyframe (a broken tween's warning beside Ease), SOUND; each
/// change one History step.
fn frame_props(ui: &mut egui::Ui, s: &mut Session) {
    use ide_command::frames::{LabelType, Op, Tween, TweenProps};
    let Some(tl) = s.timeline() else { return };
    let Some(li) = s.selected_layer else { return };
    let Some(layer) = tl.layers.iter().flat_map(|l| l.iter()).nth(li) else {
        return;
    };
    if ide_command::ik::is_armature(layer) && s.frame_sel.is_some() {
        armature(ui, s, li);
        return;
    }
    let f = s.frame_sel.map_or(s.current().frame, |x| x.frames.0);
    let Some((ki, fr)) = layer
        .frames
        .iter()
        .flat_map(|l| l.iter())
        .enumerate()
        .find(|(_, fr)| {
            let i = fr.index.unwrap_or(0);
            i <= f && f < i + fr.duration()
        })
        .map(|(k, fr)| (k, fr.clone()))
    else {
        return;
    };
    let warning = ide_command::frames::tween_warning(layer, ki);
    // A motion tween span: legacy 5.5's Motion Tween inspector (piMotionTweenHdr): "Motion Tween"
    // and the instance's name, then EASE, ROTATION, PATH, OPTIONS; no label or sound.
    let motion = ide_tween::xfl::motion_object(&fr).is_some();
    let span = motion.then(|| crate::motion_editor::span(s)).flatten();
    let mut motion_name: Option<(ide_command::ElementPath, String)> = None;
    kind_header(ui, crate::icons::Icon::KindFrame, |ui| {
        if motion {
            ui.label("Motion Tween");
            let inst = match fr.elements.iter().flat_map(|l| l.iter()).next() {
                Some(ide_model::PageElement::SymbolInstance(i)) => Some(i),
                _ => None,
            };
            let named = inst.filter(|i| i.symbol_type.as_deref() != Some("graphic"));
            let cur = named.and_then(|i| i.name.clone()).unwrap_or_default();
            let id = crate::kept::owner(s).with(("motion", li, fr.index));
            let n = ui
                .add_enabled_ui(named.is_some() && span.is_some(), |ui| {
                    crate::kept::instance_name(ui, id, Some(&cur), "Instance name", 150.0)
                })
                .inner;
            if let Some(n) = n
                && let Some((fp, _)) = &span
            {
                motion_name = Some((
                    ide_command::ElementPath {
                        timeline: fp.timeline.clone(),
                        layer: fp.layer,
                        keyframe: fp.keyframe,
                        element: vec![0],
                    },
                    n.trim().to_owned(),
                ));
            }
        } else {
            ui.horizontal(|ui| {
                ui.label("Frame");
                // The Actionscript panel button, as on instances.
                if actions_button(ui) {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(egui::Id::new("frame actions"), true));
                }
            });
        }
    });
    let start = fr.index.unwrap_or(0);
    let sel = crate::session::FrameSel {
        layers: (li, li),
        frames: (start, start + 1),
    };
    let mut op: Option<(&str, Op)> = None;
    let mut relabel: Option<(Option<String>, LabelType)> = None;

    // Label: its name (committed on Enter or leaving the field) and type.
    let id = ui.id().with(("frame-label", li, start));
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| fr.name.clone().unwrap_or_default());
    let kind = match fr.label_type.as_deref() {
        Some("comment") => LabelType::Comment,
        Some("anchor") => LabelType::Anchor,
        _ => LabelType::Name,
    };
    if !motion && section(ui, "LABEL") {
        ui.horizontal(|ui| {
            ui.add_sized(
                [90.0, 16.0],
                egui::Label::new(egui::RichText::new("Name").weak()),
            );
            let r = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(110.0))
                .on_hover_text("Frame label");
            if r.lost_focus() {
                let t = text.trim().to_owned();
                if Some(&t) != fr.name.as_ref() && !(t.is_empty() && fr.name.is_none()) {
                    relabel = Some((Some(t), kind));
                }
                ui.data_mut(|d| d.remove::<String>(id));
            } else if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, text.clone()));
            }
        });
        // Type: greyed until the frame has a label.
        {
            let name = fr.name.clone();
            let mut k = kind;
            ui.horizontal(|ui| {
                if name.is_none() {
                    ui.disable();
                }
                ui.add_sized(
                    [90.0, 16.0],
                    egui::Label::new(egui::RichText::new("Type").weak()),
                );
                egui::ComboBox::from_id_salt(("label-type", li, start))
                    .selected_text(match k {
                        LabelType::Name => "Name",
                        LabelType::Comment => "Comment",
                        LabelType::Anchor => "Anchor",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut k, LabelType::Name, "Name");
                        ui.selectable_value(&mut k, LabelType::Comment, "Comment");
                        ui.selectable_value(&mut k, LabelType::Anchor, "Anchor");
                    })
                    .response
                    .on_hover_text("Label type");
            });
            if k != kind && name.is_some() {
                relabel = Some((None, k));
            }
        }
    }

    // Tweening.
    let tween = match fr.tween_type.as_deref() {
        Some("motion") => Some(Tween::Classic),
        Some("shape") => Some(Tween::Shape),
        None => Some(Tween::None),
        _ => None,
    };
    ui.add_space(4.0);
    let mut motion_ease = None;
    let mut motion_orient = None;
    let mut motion_rot: Option<f64> = None;
    let mut motion_path: Option<[Option<f64>; 4]> = None;
    let mut motion_sync: Option<bool> = None;
    let mut open_ease = false;
    let mut tween_alert = None;
    match tween {
        None => {
            if section(ui, "EASE") {
                // Its ease: the first of its eases, over every property.
                let cur = ide_tween::xfl::motion_object(&fr)
                    .and_then(|m| m.time_maps.first().map(|t| t.strength))
                    .unwrap_or(0.0);
                let id = crate::kept::owner(s).with(("motion ease", li, start));
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [90.0, 16.0],
                        egui::Label::new(egui::RichText::new("Ease").weak()),
                    );
                    motion_ease = crate::kept::number(ui, id, cur, "Easing value", |d| {
                        d.range(-100.0..=100.0).max_decimals(0)
                    })
                    .map(f64::round);
                });
            }
            // ROTATION: the turn over the span.
            if section(ui, "ROTATION") {
                if let Some((fp, _)) = &span {
                    use ide_command::motion_props::{Direction, Rotation};
                    let rot = Rotation::of(ide_command::motion_props::rotation(&s.doc, fp));
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [90.0, 16.0],
                            egui::Label::new(egui::RichText::new("Rotate").weak()),
                        );
                        let id = crate::kept::owner(s).with(("motion rotation", li, start));
                        let times = crate::kept::number(
                            ui,
                            id.with("times"),
                            rot.times,
                            "Rotation count",
                            |d| d.range(0..=9999),
                        );
                        ui.label("time(s)  +");
                        let deg = crate::kept::number(
                            ui,
                            id.with("degrees"),
                            rot.degrees,
                            "Additional Rotation",
                            |d| d.range(0.0..=f64::MAX).max_decimals(1).suffix("°"),
                        );
                        if times.is_some() || deg.is_some() {
                            let (times, deg) =
                                (times.unwrap_or(rot.times), deg.unwrap_or(rot.degrees));
                            motion_rot = Some(Rotation::typed(times, deg, rot.direction).total());
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [90.0, 16.0],
                            egui::Label::new(egui::RichText::new("Direction").weak()),
                        );
                        let mut d = rot.direction;
                        let name = |d: Direction| match d {
                            Direction::None => "none",
                            Direction::Cw => "CW",
                            Direction::Ccw => "CCW",
                        };
                        egui::ComboBox::from_id_salt(("motion direction", li, start))
                            .selected_text(name(d))
                            .show_ui(ui, |ui| {
                                for x in [Direction::None, Direction::Cw, Direction::Ccw] {
                                    ui.selectable_value(&mut d, x, name(x));
                                }
                            })
                            .response
                            .on_hover_text("Rotation options");
                        if d != rot.direction {
                            motion_rot = Some(rot.with_direction(d).total());
                        }
                    });
                }
                let on = ide_tween::xfl::motion_object(&fr).is_some_and(|m| m.orient_to_path);
                let mut o = on;
                ui.horizontal(|ui| {
                    ui.add_space(94.0);
                    ui.checkbox(&mut o, "Orient to path")
                        .on_hover_text("Path rotation");
                });
                if o != on {
                    motion_orient = Some(o);
                }
            }
            // PATH: the bounds of the path, on the stage.
            if let Some((fp, _)) = &span
                && let Some((x, y, w, h)) = ide_command::motion_props::path_bounds(&s.doc, fp)
                && section(ui, "PATH")
            {
                let units = s.doc.dom.ruler_units();
                let done = |r: &egui::Response| r.drag_stopped() || (r.changed() && !r.dragged());
                ui.horizontal(|ui| {
                    let (mut nx, mut ny) = (x, y);
                    ui.add_sized(
                        [20.0, 16.0],
                        egui::Label::new(egui::RichText::new("X").weak()),
                    );
                    let rx = ui
                        .add(unit_field(units, &mut nx))
                        .on_hover_text("Selection X position");
                    ui.add_sized(
                        [20.0, 16.0],
                        egui::Label::new(egui::RichText::new("Y").weak()),
                    );
                    let ry = ui
                        .add(unit_field(units, &mut ny))
                        .on_hover_text("Selection Y position");
                    if done(&rx) && nx != x {
                        motion_path = Some([Some(nx), None, None, None]);
                    }
                    if done(&ry) && ny != y {
                        motion_path = Some([None, Some(ny), None, None]);
                    }
                });
                let lock_id = egui::Id::new("properties path lock");
                let mut locked = ui.data(|d| d.get_temp::<bool>(lock_id)).unwrap_or(false);
                ui.horizontal(|ui| {
                    let icon = if locked {
                        crate::icons::Icon::ConstrainOn
                    } else {
                        crate::icons::Icon::ConstrainOff
                    };
                    if crate::icons::small_button(ui, icon, false, true)
                        .on_hover_text("Lock width and height together")
                        .clicked()
                    {
                        locked = !locked;
                        ui.data_mut(|d| d.insert_temp(lock_id, locked));
                    }
                    use ide_command::motion_props::shown_size;
                    let (w0, h0) = (shown_size(w), shown_size(h));
                    let (mut nw, mut nh) = (w0, h0);
                    ui.add_sized(
                        [20.0, 16.0],
                        egui::Label::new(egui::RichText::new("W").weak()),
                    );
                    let rw = ui
                        .add_enabled(w > 1e-9, unit_field(units, &mut nw).range(1.0..=f64::MAX))
                        .on_hover_text("Selection width");
                    ui.add_sized(
                        [20.0, 16.0],
                        egui::Label::new(egui::RichText::new("H").weak()),
                    );
                    let rh = ui
                        .add_enabled(h > 1e-9, unit_field(units, &mut nh).range(1.0..=f64::MAX))
                        .on_hover_text("Selection height");
                    if done(&rw) && nw != w0 {
                        let k = nw / w;
                        motion_path = Some([
                            None,
                            None,
                            Some(nw),
                            locked.then_some(h * k).filter(|_| h > 1e-9),
                        ]);
                    }
                    if done(&rh) && nh != h0 {
                        let k = nh / h;
                        motion_path = Some([
                            None,
                            None,
                            locked.then_some(w * k).filter(|_| w > 1e-9),
                            Some(nh),
                        ]);
                    }
                });
            }
            // OPTIONS.
            if let Some((fp, _)) = &span
                && section(ui, "OPTIONS")
            {
                let on = ide_command::motion_props::sync(&s.doc, fp);
                let mut o = on;
                ui.checkbox(&mut o, "Sync graphic symbols")
                    .on_hover_text("Sync symbols");
                if o != on {
                    motion_sync = Some(o);
                }
            }
        }
        Some(t) => {
            // TWEENING: a classic or shape tween's settings (none on an untweened keyframe;
            // tweens are made from the Insert menu and the Timeline).
            if t != Tween::None && section(ui, "TWEENING") {
                let mut p = TweenProps::default();
                let mut ease = -fr.acceleration.unwrap_or(0);
                // A classic tween's custom ease shows as "-", the pencil opening Edit Easing.
                let custom = t == Tween::Classic && fr.has_custom_ease == Some(true);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [90.0, 16.0],
                        egui::Label::new(egui::RichText::new("Ease").weak()),
                    );
                    if custom {
                        ui.label("-");
                    } else if ui
                        .add(egui::DragValue::new(&mut ease).range(-100..=100))
                        .on_hover_text("Easing value")
                        .changed()
                    {
                        p.ease = Some(ease);
                    }
                    if !custom && ease != 0 {
                        ui.label(if ease < 0 { "in" } else { "out" });
                    }
                    // A tween that can't play: the warning, its alert saying why.
                    if let Some(w) = warning
                        && crate::icons::small_button(
                            ui,
                            crate::icons::Icon::TweenWarning,
                            false,
                            true,
                        )
                        .on_hover_text("Tween warning")
                        .clicked()
                    {
                        tween_alert = Some(w.message());
                    }
                    if t == Tween::Classic && ui.button("✏").on_hover_text("Edit easing").clicked()
                    {
                        open_ease = true;
                    }
                });
                if t == Tween::Classic {
                    let rot = fr.motion_tween_rotate.clone().unwrap_or("auto".into());
                    let times = fr.motion_tween_rotate_times.unwrap_or(1);
                    let (mut r, mut n) = (rot.clone(), times);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [90.0, 16.0],
                            egui::Label::new(egui::RichText::new("Rotate").weak()),
                        );
                        egui::ComboBox::from_id_salt(("rotate", li, start))
                            .selected_text(match r.as_str() {
                                "none" => "None",
                                "clockwise" => "CW",
                                "counter-clockwise" => "CCW",
                                _ => "Auto",
                            })
                            .show_ui(ui, |ui| {
                                for (v, l) in [
                                    ("none", "None"),
                                    ("auto", "Auto"),
                                    ("clockwise", "CW"),
                                    ("counter-clockwise", "CCW"),
                                ] {
                                    ui.selectable_value(&mut r, v.to_owned(), l);
                                }
                            })
                            .response
                            .on_hover_text("Rotation options");
                        // The turns: set for CW / CCW only.
                        ui.label("×");
                        ui.add_enabled(
                            matches!(r.as_str(), "clockwise" | "counter-clockwise"),
                            egui::DragValue::new(&mut n).range(0..=65535),
                        )
                        .on_hover_text("Rotation count");
                    });
                    if r != rot || n != times {
                        p.rotate = Some((r, n));
                    }
                    let flag = |ui: &mut egui::Ui, label: &str, v: bool, tip: &str| {
                        let mut x = v;
                        ui.checkbox(&mut x, label).on_hover_text(tip);
                        (x != v).then_some(x)
                    };
                    // As legacy 5.5 sets them out: Snap, Orient to path; Sync, Scale.
                    egui::Grid::new(("tween-flags", li, start)).show(ui, |ui| {
                        p.snap = flag(
                            ui,
                            "Snap",
                            fr.motion_tween_snap == Some(true),
                            "Snap to guide",
                        );
                        p.orient = flag(
                            ui,
                            "Orient to path",
                            fr.motion_tween_orient_to_path == Some(true),
                            "Path rotation",
                        );
                        ui.end_row();
                        p.sync = flag(
                            ui,
                            "Sync",
                            fr.motion_tween_sync == Some(true),
                            "Sync symbols",
                        );
                        p.scale = flag(ui, "Scale", fr.motion_tween_scale != Some(false), "Scale");
                        ui.end_row();
                    });
                } else {
                    let blend = fr
                        .shape_tween_blend
                        .clone()
                        .unwrap_or("distributive".into());
                    let mut b = blend.clone();
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [90.0, 16.0],
                            egui::Label::new(egui::RichText::new("Blend").weak()),
                        );
                        egui::ComboBox::from_id_salt(("blend", li, start))
                            .selected_text(if b == "angular" {
                                "Angular"
                            } else {
                                "Distributive"
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut b,
                                    "distributive".to_owned(),
                                    "Distributive",
                                );
                                ui.selectable_value(&mut b, "angular".to_owned(), "Angular");
                            })
                            .response
                            .on_hover_text("Morph type");
                    });
                    if b != blend {
                        p.blend = Some(b);
                    }
                }
                if p != TweenProps::default() {
                    op = Some(("Tween Settings", Op::Props(start, p)));
                }
            }
        }
    }
    let (sound_op, edit_envelope) = if motion {
        (None, false)
    } else {
        crate::sound::frame_section(ui, s, &fr, li, start)
    };
    if let Some(o) = sound_op {
        op = Some(o);
    }
    if edit_envelope {
        s.open_envelope = Some((li, start));
    }
    if open_ease {
        s.open_ease = Some((li, start));
    }
    if let Some(m) = tween_alert {
        s.notice = Some(m.to_owned());
    }
    let keep = s.frame_sel;
    for r in [
        motion_rot.map(|v| s.span_rotation(v)),
        motion_path.map(|[x, y, w, h]| s.span_path(x, y, w, h)),
        motion_sync.map(|on| s.span_sync(on)),
        motion_name.map(|(p, n)| s.set_instance_at(&p, ide_command::symbol::InstanceProp::Name(n))),
    ]
    .into_iter()
    .flatten()
    {
        report(r);
        s.frame_sel = keep;
    }
    if let Some(on) = motion_orient {
        let keep = s.frame_sel;
        if let Err(e) = s.motion_act(crate::motion_editor::MotionAct::Orient(on)) {
            log::warn!("Orient to path: {e}");
        }
        s.frame_sel = keep;
    }
    if let Some(v) = motion_ease {
        let keep = s.frame_sel;
        if let Err(e) = s.motion_act(crate::motion_editor::MotionAct::Easing(v)) {
            log::warn!("Ease: {e}");
        }
        s.frame_sel = keep;
    }
    if let Some((name, kind)) = relabel
        && let Err(e) = s.label_frames(li, start, name.as_deref(), Some(kind))
    {
        log::warn!("Frame Label: {e}");
    }
    if let Some((label, op)) = op {
        let keep = s.frame_sel;
        if let Err(e) = s.frames_op(label, sel, &op) {
            log::warn!("{label}: {e}");
        }
        s.frame_sel = keep;
    }
}

/// The selected element: its kind and position, X and Y editable (as a move).
fn selection(ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
    let [er] = s.selection[..] else {
        if s.selection.len() > 1 || (!s.selection.is_empty() && !s.parts.is_empty()) {
            return mixed(ui, s);
        }
        return None;
    };
    if !s.parts.is_empty() {
        return mixed(ui, s);
    }
    let path = s.path(er);
    let el = ide_command::element(&s.doc, &path)?.clone();
    use ide_model::PageElement as E;
    if matches!(el, E::SymbolInstance(_)) && s.is_shape_armature(er) {
        ik_shape(ui, s, er);
        return None;
    }
    let (kind, name) = match &el {
        E::SymbolInstance(i) => (
            match i.symbol_type.as_deref().unwrap_or("movie clip") {
                // A compiled clip (AS2 v2 component), as legacy 5.5 heads it.
                _ if i.is_compiled_clip() => "SWF",
                "graphic" => "Graphic",
                "button" => "Button",
                _ => "Movie Clip",
            },
            i.library_item_name.clone().unwrap_or_default(),
        ),
        E::BitmapInstance(b) => ("Bitmap", b.library_item_name.clone().unwrap_or_default()),
        // As legacy 5.5 names them: a video object for ActionScript is "Linked Video".
        E::Video(v) => (
            if video_is_special(&s.doc, v) {
                "Linked Video"
            } else {
                "Embedded Video"
            },
            v.library_item_name.clone().unwrap_or_default(),
        ),
        E::Text(t) => (
            match t.kind.as_str() {
                "DOMDynamicText" => "Dynamic Text",
                "DOMInputText" => "Input Text",
                _ => "Static Text",
            },
            String::new(),
        ),
        E::Group(_) => ("Group", String::new()),
        E::Shape(sh) if sh.is_drawing_object == Some(true) => ("Drawing object", String::new()),
        E::Shape(_) => ("Shape", String::new()),
        E::Primitive(p) => (
            if p.kind == "DOMOvalObject" {
                "Oval primitive"
            } else {
                "Rectangle primitive"
            },
            String::new(),
        ),
    };
    let mut act = None;
    // A text field's heading is the text settings' header. A symbol instance's: its name field and
    // behaviour beside the icon; the others': the kind's name.
    use crate::icons::Icon as I;
    let icon = match &el {
        E::SymbolInstance(i) if i.is_compiled_clip() => I::Swc,
        E::SymbolInstance(i) => match i.symbol_type.as_deref() {
            Some("graphic") => I::LibGraphic,
            Some("button") => I::LibButton,
            _ => I::LibMovieClip,
        },
        E::BitmapInstance(_) => I::LibBitmap,
        E::Video(_) => I::LibVideo,
        E::Text(_) => I::Text,
        E::Shape(sh) if sh.is_drawing_object == Some(true) => I::ObjectDrawing,
        E::Primitive(p) if p.kind == "DOMOvalObject" => I::OvalPrimitive,
        E::Primitive(_) => I::RectanglePrimitive,
        _ => I::KindShape,
    };
    match &el {
        E::Text(_) => {}
        E::SymbolInstance(i) if !i.is_compiled_clip() => {
            act = kind_header(ui, icon, |ui| instance_top(ui, s, i));
        }
        _ => kind_header(ui, icon, |ui| {
            ui.add_space(4.0);
            ui.label(kind);
        }),
    }
    if let E::SymbolInstance(i) = &el {
        if let Some(a) = instance_header(ui, s, i, &name) {
            act = Some(a);
        }
    } else if let E::Video(v) = &el {
        let id = crate::kept::owner(s);
        if let Some(n) =
            crate::kept::instance_name(ui, id, v.name.as_deref(), "Instance name", f32::INFINITY)
        {
            use ide_command::symbol::InstanceProp as P;
            report(s.set_instance(P::Name(n)));
        }
        // Swap… opens Swap Video; an embedded video's source and its description.
        ui.horizontal(|ui| {
            label(ui, "Instance of:");
            ui.label(&name);
            if ui
                .button("Swap...")
                .on_hover_text("Swap source files")
                .clicked()
            {
                act = Some(Act::SwapVideo);
            }
        });
        if video_is_special(&s.doc, v) {
            row(ui, "Source", "None (external video)");
        } else {
            ui.scope(|ui| row(ui, "Source", format!("{name} (embedded)")))
                .response
                .on_hover_text("Source file");
            if let Some(d) = crate::library_tools::video_description(&s.doc, &name) {
                ui.horizontal(|ui| {
                    ui.add_space(94.0);
                    ui.add(egui::Label::new(d).truncate())
                        .on_hover_text("Source description");
                });
            }
        }
    } else if let E::BitmapInstance(_) = &el {
        // Edit… (Edit with…, on when the bitmap has a source file) and Swap… (Swap Bitmap).
        let editable = s.doc.dom.media.iter().flat_map(|l| l.iter()).any(|m| {
            m.name.as_deref() == Some(name.as_str()) && m.source_external_filepath.is_some()
        });
        ui.horizontal(|ui| {
            ui.add_space(94.0);
            if ui
                .add_enabled(editable, egui::Button::new("Edit..."))
                .on_hover_text("Edit the bitmap with another application")
                .clicked()
            {
                act = Some(Act::EditBitmap);
            }
        });
        ui.horizontal(|ui| {
            label(ui, "Instance of:");
            ui.label(&name);
            if ui
                .button("Swap...")
                .on_hover_text("Swap the bitmap for one in the library")
                .clicked()
            {
                act = Some(Act::SwapBitmap);
            }
        });
    } else if !name.is_empty() {
        row(ui, "Instance of", name);
    }
    let mut moved = None;
    // Position and size: the element's bounds as JSFL's left, top, width and height give them (a
    // primitive's without its stroke, as legacy 5.5 shows them), else as drawn.
    // In a motion tween, everything as it is at the playhead.
    let shown =
        ide_command::motion::posed(&s.doc, &path, s.edit_at()).unwrap_or_else(|| el.clone());
    if section(ui, "POSITION AND SIZE") {
        let (bx0, by0, x1, y1) = match ide_command::align::bounds_of(&s.doc, &shown) {
            Some(b) => (b[0] / 20.0, b[1] / 20.0, b[2] / 20.0, b[3] / 20.0),
            None => {
                let view = ide_render::View {
                    width: 1,
                    height: 1,
                    zoom: 1.0,
                    origin: (0.0, 0.0),
                    aa_n: 4,
                    background: ide_render::Rgba::new(0, 0, 0, 255),
                    stage: None,
                    matrix: ide_render::IDENTITY,
                    grid: None,
                    pixel_grid: None,
                };
                let timeline = s.current().timeline.clone();
                let frame = s.edit_at();
                s.renderer.element_rect(&timeline, frame, er, &view)?
            }
        };
        let units = s.doc.dom.ruler_units();
        // X and Y: an instance's registration point, else the left and top; either way a typed
        // value moves the element.
        let (x0, y0) =
            ide_command::transform::panel_anchor_of(&s.doc, &shown).unwrap_or((bx0, by0));
        let (mut x, mut y) = (x0, y0);
        ui.horizontal(|ui| {
            ui.add_sized(
                [20.0, 16.0],
                egui::Label::new(egui::RichText::new("X").weak()),
            );
            let rx = ui
                .add(unit_field(units, &mut x))
                .on_hover_text("Selection X position");
            ui.add_sized(
                [20.0, 16.0],
                egui::Label::new(egui::RichText::new("Y").weak()),
            );
            let ry = ui
                .add(unit_field(units, &mut y))
                .on_hover_text("Selection Y position");
            if (rx.changed() || ry.changed()) && (x != x0 || y != y0) {
                moved = Some((x - x0, y - y0));
            }
        });
        // W and H: a scale about the point X and Y show (legacy 5.5's panel; JSFL's element.width
        // scales about the transformation point instead); locked, both by the typed one's factor.
        // Primitives as below.
        let (w0, h0) = (x1 - bx0, y1 - by0);
        let (mut w, mut h) = (w0, h0);
        // "Lock width and height values together": one setting for every selection.
        let lock_id = egui::Id::new("properties wh lock");
        let mut locked = ui
            .ctx()
            .data_mut(|d| *d.get_persisted_mut_or_default::<bool>(lock_id));
        ui.horizontal(|ui| {
            let icon = if locked {
                crate::icons::Icon::ConstrainOn
            } else {
                crate::icons::Icon::ConstrainOff
            };
            if crate::icons::small_button(ui, icon, false, true)
                .on_hover_text("Lock width and height values together")
                .clicked()
            {
                locked = !locked;
                ui.ctx().data_mut(|d| d.insert_persisted(lock_id, locked));
            }
            ui.add_sized(
                [20.0, 16.0],
                egui::Label::new(egui::RichText::new("W").weak()),
            );
            let rw = ui
                .add(unit_field(units, &mut w).range(1.0..=f64::MAX))
                .on_hover_text("Selection width");
            ui.add_sized(
                [20.0, 16.0],
                egui::Label::new(egui::RichText::new("H").weak()),
            );
            let rh = ui
                .add(unit_field(units, &mut h).range(1.0..=f64::MAX))
                .on_hover_text("Selection height");
            // A primitive: legacy 5.5's panel resizes a rectangle and scales an oval, each keeping
            // its left and top; with the lock, the other side follows.
            if let E::Primitive(_) = &el {
                let size = if rw.changed() && w != w0 {
                    Some((true, w))
                } else if rh.changed() && h != h0 {
                    Some((false, h))
                } else {
                    None
                };
                if let Some((width, want)) = size {
                    let set = if locked {
                        ide_command::primitive::set_size_locked
                    } else {
                        ide_command::primitive::set_size
                    };
                    match set(&s.doc, &path, width, want) {
                        Ok(Some(c)) => report(s.edit("Size", c)),
                        Ok(None) => {}
                        Err(e) => eprintln!("size: {e}"),
                    }
                }
                return;
            }
            let factor = |width: bool, want: f64| {
                ide_command::align::resize_factor_of(&s.doc, &shown, width, want)
            };
            let k = if rw.changed() && w != w0 {
                factor(true, w).map(|k| if locked { (k, k) } else { (k, 1.0) })
            } else if rh.changed() && h != h0 {
                factor(false, h).map(|k| if locked { (k, k) } else { (1.0, k) })
            } else {
                None
            };
            if let Some((kx, ky)) = k
                && let Err(e) = s.panel_resize(kx, ky)
            {
                eprintln!("size: {e}");
            }
        });
    }
    // A text field: its character settings and filters follow in the text settings.
    if let E::Text(_) = &el {
        return act.or(moved.map(|(dx, dy)| Act::Nudge(dx, dy)));
    }
    // A compiled clip: only its parameters follow (no colour effect, display or filters).
    if let E::SymbolInstance(i) = &el
        && i.is_compiled_clip()
    {
        let browse = component_parameters(ui, s, &path);
        let cues = crate::cue_points_ui::section(ui, s).map(|a| match a {
            crate::cue_points_ui::Ask::Import => Act::ImportCuePoints,
            crate::cue_points_ui::Ask::Export(t) => Act::ExportCuePoints(t),
        });
        return act
            .or(browse)
            .or(cues)
            .or(moved.map(|(dx, dy)| Act::Nudge(dx, dy)));
    }
    // A component's instance: Color Effect, Display, then its parameters; no 3D Position and View,
    // no Filters.
    if let E::SymbolInstance(i) = &el
        && i.is_component()
    {
        color_effect(ui, s, i);
        crate::filters_ui::show(ui, s, &el);
        let browse = component_parameters(ui, s, &path);
        return act.or(browse).or(moved.map(|(dx, dy)| Act::Nudge(dx, dy)));
    }
    if let E::SymbolInstance(i) = &el {
        three_d_section(ui, s, i);
        match &shown {
            E::SymbolInstance(now) => color_effect(ui, s, now),
            _ => color_effect(ui, s, i),
        }
        instance_sections(ui, s, i);
    }
    crate::filters_ui::show(ui, s, &shown);
    fill_stroke(ui, s);
    if let E::Primitive(p) = &el {
        let mut o = ide_command::primitive::Options::of(p);
        if primitive_options(ui, &mut o, p.kind == "DOMOvalObject")
            && let Err(e) = s.set_primitive_options(er, &o)
        {
            eprintln!("primitive options: {e}");
        }
    }
    act.or(moved.map(|(dx, dy)| Act::Nudge(dx, dy)))
}

/// A symbol instance's header, as legacy 5.5's Properties panel has it: the instance name (not for
/// graphics), the behaviour menu, and "Instance of" with Swap…. Returns whether Swap… was clicked.
fn instance_header(
    ui: &mut egui::Ui,
    s: &mut Session,
    i: &ide_model::SymbolInstance,
    of: &str,
) -> Option<Act> {
    use ide_command::symbol::InstanceProp as P;
    // A compiled clip: its name and what it is an instance of (no behaviour, no Swap).
    if i.is_compiled_clip() {
        let id = crate::kept::owner(s);
        if let Some(n) =
            crate::kept::instance_name(ui, id, i.name.as_deref(), "Instance name", f32::INFINITY)
        {
            report(s.set_instance(P::Name(n)));
        }
        // Instance of, and the button that opens the Component Inspector.
        let mut inspector = false;
        ui.horizontal(|ui| {
            label(ui, "Instance of:");
            ui.label(of);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                inspector = crate::icons::small_button(
                    ui,
                    crate::icons::Icon::PanelComponentInspector,
                    false,
                    true,
                )
                .on_hover_text("Bindings and Schema panel")
                .clicked();
            });
        });
        return inspector.then_some(Act::ComponentInspector);
    }
    let mut swap = false;
    ui.horizontal(|ui| {
        // A component's instance: "Component: Button".
        label(
            ui,
            if i.is_component() {
                "Component:"
            } else {
                "Instance of:"
            },
        );
        ui.label(of);
        swap = ui
            .button("Swap...")
            .on_hover_text(if i.is_component() {
                "Swap to another instance"
            } else {
                "Swap symbol"
            })
            .clicked();
    });
    swap.then_some(Act::Swap)
}

/// A symbol instance's header beside its icon: the instance name and the Actionscript panel button
/// (none for a graphic, which has no name), then the behaviour.
fn instance_top(ui: &mut egui::Ui, s: &mut Session, i: &ide_model::SymbolInstance) -> Option<Act> {
    use ide_command::symbol::InstanceProp as P;
    let behavior = i.symbol_type.clone().unwrap_or_else(|| "movie clip".into());
    let mut act = None;
    ui.horizontal(|ui| {
        if behavior == "graphic" {
            ui.add_space(20.0);
            return;
        }
        let tip = if i.is_component() {
            "Instance Name"
        } else {
            "Instance name"
        };
        let (id, width) = (crate::kept::owner(s), ui.available_width() - 26.0);
        if let Some(n) = crate::kept::instance_name(ui, id, i.name.as_deref(), tip, width) {
            report(s.set_instance(P::Name(n)));
        }
        if actions_button(ui) {
            act = Some(Act::ShowActions);
        }
    });
    let mut b = behavior.clone();
    egui::ComboBox::from_id_salt("instance behavior")
        .selected_text(behavior_label(&b))
        .show_ui(ui, |ui| {
            for t in ["movie clip", "button", "graphic"] {
                ui.selectable_value(&mut b, t.to_owned(), behavior_label(t));
            }
        })
        .response
        .on_hover_text(if i.is_component() {
            "Object type"
        } else {
            "Instance behavior"
        });
    // A graphic has no script: legacy 5.5 asks before the instance's goes.
    if b != behavior {
        let scripted = i.script().is_some_and(|t| !t.trim().is_empty());
        match &s.selection[..] {
            [er] if b == "graphic" && scripted => {
                let path = s.path(*er);
                s.warning = Some(crate::warnings::Pending::new(
                    crate::prefs::WARN_SYMBOL_CONVERSION,
                    crate::warnings::Then::InstanceBehavior { path, behavior: b },
                ));
            }
            _ => report(s.set_instance(P::Behavior(b))),
        }
    }
    act
}

/// COMPONENT PARAMETERS, as legacy 5.5's Properties panel shows a compiled clip's and a
/// component's: every parameter, a Boolean as a check box, a List as a menu of its choices, a Color
/// as a swatch, a Collection as its items with a pencil opening the Values dialog, the rest as text
/// (applied on Enter or leaving it).
fn component_parameters(
    ui: &mut egui::Ui,
    s: &mut Session,
    path: &ide_command::ElementPath,
) -> Option<Act> {
    let params = ide_command::component::params(&s.doc, path)?;
    let as3 = ide_publish::Settings::of(&s.doc).as_version >= 3;
    let db = s.renderer.fonts().cloned();
    if !section(ui, "COMPONENT PARAMETERS") {
        return None;
    }
    let mut set: Option<(String, String)> = None;
    egui::Grid::new("compiled clip params")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Property").weak());
            ui.label(egui::RichText::new("Value").weak());
            ui.end_row();
            for p in &params {
                ui.label(&p.name);
                match p.kind.as_str() {
                    "Boolean" => {
                        let mut b = p.value == "true";
                        if ui.checkbox(&mut b, "").changed() {
                            set = Some((p.name.clone(), b.to_string()));
                        }
                    }
                    // Shown as legacy 5.5 does; edited in CUE POINTS below or with the pencil's Cue
                    // Points dialog.
                    "Video Cue Points" => {
                        let t = ide_command::cue_points::summary(&ide_command::cue_points::parse(
                            &p.value,
                        ));
                        if pencil_row(ui, &t, true, "Cue Points") {
                            crate::cue_dialog::open(ui.ctx(), &p.name, &p.value);
                        }
                    }
                    "Color" => {
                        let hex = p.value.trim_start_matches('#').trim_start_matches("0x");
                        let n = u32::from_str_radix(hex, 16).unwrap_or(0);
                        let mut c = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
                        if crate::swatch_popup::rgb_button(
                            ui,
                            &mut c,
                            crate::swatch_popup::PLAIN,
                            Some(&s.doc),
                        )
                        .changed()
                        {
                            set = Some((
                                p.name.clone(),
                                format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]),
                            ));
                        }
                    }
                    "Collection" => {
                        let c = ide_command::component::Collection::parse(&p.value);
                        let text = c.as_ref().map_or_else(|| p.value.clone(), |c| c.summary());
                        if pencil_row(ui, &text, c.is_some(), "Edit values")
                            && let Some(c) = c
                        {
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(values_id(), (p.name.clone(), c, 0usize))
                            });
                        }
                    }
                    // Legacy 5.5's Values dialog for an Array.
                    // An Object's too, its names fixed.
                    "Array" | "Object" => {
                        let text = if p.kind == "Object" {
                            ide_command::component::object_summary(&p.value)
                        } else {
                            ide_command::component::array_summary(&p.value)
                        };
                        if pencil_row(ui, &text, true, "Edit values") {
                            let st = ValuesEdit::new(&p.name, &p.kind, &p.value, true);
                            ui.ctx().data_mut(|d| d.insert_temp(values_edit_id(), st));
                        }
                    }
                    // A menu of the device fonts and the installed ones that takes a typed name
                    // too.
                    "Font Name" => {
                        if let Some(v) = font_name_combo(
                            ui,
                            ("font name param", crate::kept::owner(s), &p.name),
                            &p.value,
                            db.as_deref(),
                        ) {
                            set = Some((p.name.clone(), v));
                        }
                    }
                    "Video Content Path" => {
                        if pencil_row(ui, &p.value, true, "Content Path") {
                            let st = ContentPath {
                                name: p.name.clone(),
                                path: p.value.clone(),
                                match_size: true,
                            };
                            ui.ctx().data_mut(|d| d.insert_temp(content_path_id(), st));
                        }
                    }
                    "Video Skin" => {
                        let text = if p.value.is_empty() { "None" } else { &p.value };
                        if pencil_row(ui, text, true, "Select Skin") {
                            let color = params
                                .iter()
                                .find(|q| q.kind == "Color" && q.name == "skinBackgroundColor")
                                .map(|q| {
                                    let hex = q.value.trim_start_matches('#');
                                    let n = u32::from_str_radix(hex, 16).unwrap_or(0x666666);
                                    (q.name.clone(), [(n >> 16) as u8, (n >> 8) as u8, n as u8])
                                });
                            let skins = skin_files(as3);
                            let custom = !p.value.is_empty() && !skins.contains(&p.value);
                            let st = SelectSkin {
                                name: p.name.clone(),
                                skin: if custom {
                                    String::new()
                                } else {
                                    p.value.clone()
                                },
                                custom,
                                url: if custom {
                                    p.value.clone()
                                } else {
                                    String::new()
                                },
                                color: color.as_ref().map(|c| c.1),
                                color_param: color.map(|c| c.0),
                                alpha: params
                                    .iter()
                                    .find(|q| q.name == "skinBackgroundAlpha")
                                    .and_then(|q| q.value.trim().parse().ok())
                                    .unwrap_or(1.0),
                                skins,
                                as3,
                            };
                            ui.ctx().data_mut(|d| d.insert_temp(skin_id(), st));
                        }
                    }
                    // Shown as legacy 5.5 shows it, with no editor: its Select Preview Frame dialog
                    // can't be opened.
                    "Video Preview" => {
                        ui.label(if p.value.is_empty() { "None" } else { &p.value });
                    }
                    "List" if !p.choices.is_empty() => {
                        let mut v = p.value.clone();
                        egui::ComboBox::from_id_salt(("compiled clip param", &p.name))
                            .selected_text(v.clone())
                            .show_ui(ui, |ui| {
                                for c in &p.choices {
                                    ui.selectable_value(&mut v, c.clone(), c);
                                }
                            });
                        if v != p.value {
                            set = Some((p.name.clone(), v));
                        }
                    }
                    _ => {
                        let id = crate::kept::owner(s).with(("component param", &p.name));
                        if let Some(v) =
                            crate::kept::text(ui, id, &p.value, "", |t| t.desired_width(110.0))
                        {
                            set = Some((p.name.clone(), v));
                        }
                    }
                }
                ui.end_row();
            }
        });
    if let Some((name, value)) = values_dialog(ui.ctx())
        .or_else(|| array_dialog(ui.ctx()))
        .or_else(|| crate::cue_dialog::show(ui.ctx()))
        .or(set)
    {
        report(s.set_component_param(&name, &value));
    }
    let mut browse = None;
    match content_path_dialog(ui.ctx()) {
        Some(PathAnswer::Ok(name, path, m)) => report(s.set_video_source(&name, &path, m)),
        Some(PathAnswer::Browse) => browse = Some(Act::BrowseContentPath),
        None => {}
    }
    if let Some((name, value, also)) = skin_dialog(ui.ctx()) {
        report(s.set_component_params(&name, &value, &also));
    }
    browse
}

/// A component's Font Name parameter: a field that takes a typed name, and a menu of the device
/// fonts (`_sans`, `_serif`, `_typewriter`, the Japanese three) then the installed fonts. Returns
/// the new name when one is picked, or typed and confirmed (Enter or leaving the field).
pub(crate) fn font_name_combo(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &str,
    db: Option<&ide_render::fonts::FontDb>,
) -> Option<String> {
    let id = ui.id().with(("font name combo", salt));
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        out = crate::kept::text(ui, id, value, "", |t| t.desired_width(92.0));
        ui.menu_button("⏷", |ui| {
            egui::ScrollArea::vertical()
                .max_height(ui.ctx().content_rect().height() * 0.8)
                .show(ui, |ui| {
                    let english = crate::prefs::text().english_names;
                    let device = crate::prefs::DEVICE_FONTS.iter().flat_map(|g| g.iter());
                    for f in device {
                        let shown = crate::prefs::menu_name(f, english);
                        if ui.selectable_label(*f == value, shown).clicked() {
                            out = Some((*f).to_owned());
                            ui.close();
                        }
                    }
                    for f in db.map(|d| d.legacy_families()).unwrap_or_default() {
                        if ui.selectable_label(f == value, &f).clicked() {
                            out = Some(f);
                            ui.close();
                        }
                    }
                });
        });
    });
    out
}

/// A parameter row's value and, at the right, its pencil button (kept in view; the value is
/// cut to what's left). True when the pencil was clicked.
fn pencil_row(ui: &mut egui::Ui, text: &str, pencil: bool, hover: &str) -> bool {
    let w = (ui.clip_rect().right() - ui.cursor().left() - 4.0).max(40.0);
    let mut clicked = false;
    ui.allocate_ui_with_layout(
        egui::vec2(w, 18.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if pencil {
                clicked = ui.small_button("✏").on_hover_text(hover).clicked();
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(text).truncate());
            });
        },
    );
    clicked
}

/// What a Values dialog edits: an Array's items (names unused), or an Object's members.
#[derive(Clone, Debug)]
pub(crate) struct ValuesEdit {
    /// The parameter (or Component Definition's row) it is for.
    pub param: String,
    pub object: bool,
    /// An instance's Object: its members' names are the definition's, so there are no + − ⬇ ⬆ and
    /// the names can't be edited.
    pub fixed: bool,
    pub items: Vec<(String, String)>,
    pub sel: usize,
    /// A List's: the row ticked, its default.
    pub default: Option<usize>,
}

impl ValuesEdit {
    /// For parameter `param` of type `kind` (`Array` or `Object`) with stored `value`.
    pub fn new(param: &str, kind: &str, value: &str, fixed: bool) -> Self {
        use ide_command::component as c;
        let object = kind == "Object";
        let items = if object {
            c::object_items(value)
        } else {
            c::array_items(value)
                .into_iter()
                .map(|v| (String::new(), v))
                .collect()
        };
        ValuesEdit {
            param: param.to_owned(),
            object,
            fixed: fixed && object,
            items,
            sel: 0,
            default: None,
        }
    }

    /// For Component Definition's List `param`: its choices, `value` the one ticked.
    pub fn list(param: &str, choices: &[String], value: &str) -> Self {
        ValuesEdit {
            param: param.to_owned(),
            object: false,
            fixed: false,
            items: (choices.iter())
                .map(|c| (String::new(), c.clone()))
                .collect(),
            sel: 0,
            default: Some(choices.iter().position(|c| c == value).unwrap_or(0)),
        }
    }

    /// A List's choices and its default.
    pub fn choices(&self) -> (Vec<String>, String) {
        let items: Vec<String> = self.items.iter().map(|i| i.1.clone()).collect();
        let d = self.default.and_then(|d| items.get(d)).cloned();
        (items, d.unwrap_or_default())
    }

    /// The value written as legacy 5.5 writes it.
    pub fn value(&self) -> String {
        use ide_command::component as c;
        if self.object {
            c::write_object(&self.items)
        } else {
            c::write_array(&self.items.iter().map(|i| i.1.clone()).collect::<Vec<_>>())
        }
    }
}

fn values_edit_id() -> egui::Id {
    egui::Id::new("component values dialog")
}

/// Rows `a` and `b` changed places: the tick goes with its value.
fn swapped(default: &mut Option<usize>, a: usize, b: usize) {
    if let Some(d) = default {
        if *d == a {
            *d = b;
        } else if *d == b {
            *d = a;
        }
    }
}

/// Legacy 5.5's Values dialog for an Array or Object parameter: + adds a value (`defaultValue`; an
/// Object's `varName` = `defaultValue`), − removes the selected one, the arrows move it down and
/// up; an index column (an Object: its names) and the values to edit. An instance's Object has its
/// names fixed and no buttons. A List's rows have a tick, on its default. Some(true) on OK,
/// Some(false) on Cancel.
pub(crate) fn values_window(
    ctx: &egui::Context,
    id: egui::Id,
    st: &mut ValuesEdit,
) -> Option<bool> {
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("Values")
        .id(id)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show_modal(ctx, |ui| {
            let n = st.items.len();
            let sel = &mut st.sel;
            let items = &mut st.items;
            let default = &mut st.default;
            if !st.fixed {
                ui.horizontal(|ui| {
                    if ui.button("+").on_hover_text("Add value").clicked() {
                        use ide_command::component::{ARRAY_NEW_ITEM, OBJECT_NEW_ITEM};
                        let new = if st.object {
                            (OBJECT_NEW_ITEM.0.to_owned(), OBJECT_NEW_ITEM.1.to_owned())
                        } else {
                            (String::new(), ARRAY_NEW_ITEM.to_owned())
                        };
                        // A List's comes after the one selected.
                        let at = match default {
                            Some(_) if *sel < n => *sel + 1,
                            _ => n,
                        };
                        items.insert(at, new);
                        if let Some(d) = default
                            && *d >= at
                            && n > 0
                        {
                            *d += 1;
                        }
                        *sel = at;
                    }
                    if ui
                        .add_enabled(*sel < n, egui::Button::new("−"))
                        .on_hover_text("Remove value")
                        .clicked()
                    {
                        items.remove(*sel);
                        if let Some(d) = default {
                            if *d == *sel {
                                *d = 0;
                            } else if *d > *sel {
                                *d -= 1;
                            }
                        }
                        *sel = (*sel).min(items.len().saturating_sub(1));
                    }
                    if ui
                        .add_enabled(*sel + 1 < n, egui::Button::new("⬇"))
                        .on_hover_text("Move down")
                        .clicked()
                    {
                        items.swap(*sel, *sel + 1);
                        swapped(default, *sel, *sel + 1);
                        *sel += 1;
                    }
                    if ui
                        .add_enabled(*sel > 0 && *sel < n, egui::Button::new("⬆"))
                        .on_hover_text("Move up")
                        .clicked()
                    {
                        items.swap(*sel, *sel - 1);
                        swapped(default, *sel, *sel - 1);
                        *sel -= 1;
                    }
                });
            }
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_min_size(egui::vec2(220.0, 180.0));
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        egui::Grid::new("values grid")
                            .num_columns(2)
                            .striped(true)
                            .show(ui, |ui| {
                                let head = if st.object { "Name" } else { "" };
                                ui.label(egui::RichText::new(head).weak());
                                ui.label(egui::RichText::new("Value").weak());
                                ui.end_row();
                                for (k, (name, v)) in items.iter_mut().enumerate() {
                                    if st.object && !st.fixed {
                                        let r = ui.add(
                                            egui::TextEdit::singleline(name).desired_width(110.0),
                                        );
                                        crate::modal::cell(&r, name);
                                        if r.gained_focus() {
                                            *sel = k;
                                        }
                                    } else {
                                        let label = if st.object {
                                            name.clone()
                                        } else {
                                            k.to_string()
                                        };
                                        // (Not a stop for Tab.)
                                        let b = egui::Button::selectable(*sel == k, label);
                                        ui.horizontal(|ui| {
                                            if let Some(d) = default {
                                                let mut on = *d == k;
                                                if ui.checkbox(&mut on, "").clicked() {
                                                    *d = k;
                                                }
                                            }
                                            if ui.add(b.sense(egui::Sense::CLICK)).clicked() {
                                                *sel = k;
                                            }
                                        });
                                    }
                                    let r =
                                        ui.add(egui::TextEdit::singleline(v).desired_width(150.0));
                                    crate::modal::cell(&r, v);
                                    if r.gained_focus() {
                                        *sel = k;
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").cancel_clicked();
                ok = ui.button("OK").ok_clicked();
            });
        });
    (ok || cancel).then_some(ok)
}

/// The Properties panel's Values dialog for an Array or Object parameter: OK returns the
/// parameter and its value.
fn array_dialog(ctx: &egui::Context) -> Option<(String, String)> {
    let mut st: ValuesEdit = ctx.data(|d| d.get_temp(values_edit_id()))?;
    match values_window(ctx, values_edit_id(), &mut st) {
        Some(ok) => {
            ctx.data_mut(|d| d.remove::<ValuesEdit>(values_edit_id()));
            ok.then(|| (st.param.clone(), st.value()))
        }
        None => {
            ctx.data_mut(|d| d.insert_temp(values_edit_id(), st));
            None
        }
    }
}

fn content_path_id() -> egui::Id {
    egui::Id::new("component content path dialog")
}

/// The Content Path dialog's state: the parameter, the path typed and Match source
/// dimensions.
#[derive(Clone)]
struct ContentPath {
    name: String,
    path: String,
    match_size: bool,
}

enum PathAnswer {
    Ok(String, String, bool),
    Browse,
}

/// Opens the Content Path dialog for parameter `name` (its value `value`): the stage menu's
/// Set Source.
pub fn open_content_path(ctx: &egui::Context, name: &str, value: &str) {
    let st = ContentPath {
        name: name.to_owned(),
        path: value.to_owned(),
        match_size: true,
    };
    ctx.data_mut(|d| d.insert_temp(content_path_id(), st));
}

/// The Content Path dialog when Properties didn't draw it this frame (Set Source from the
/// stage, Properties hidden): its OK on the selected instance; whether Browse was pressed.
pub fn content_path_elsewhere(ctx: &egui::Context, s: &mut Session) -> Option<Act> {
    match content_path_dialog(ctx) {
        Some(PathAnswer::Ok(name, path, m)) => {
            if let Err(e) = s.set_video_source(&name, &path, m) {
                s.notice = Some(e);
            }
            None
        }
        Some(PathAnswer::Browse) => Some(Act::BrowseContentPath),
        None => None,
    }
}

/// The file dialog's choice for an open Content Path dialog.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn content_path_picked(ctx: &egui::Context, path: &str) {
    ctx.data_mut(|d| {
        if let Some(mut st) = d.get_temp::<ContentPath>(content_path_id()) {
            st.path = path.to_owned();
            d.insert_temp(content_path_id(), st);
        }
    });
}

/// Legacy 5.5's Content Path dialog for FLVPlayback's source: the path, a folder button, Match
/// source dimensions (on, greyed while the path is empty), Cancel and OK.
fn content_path_dialog(ctx: &egui::Context) -> Option<PathAnswer> {
    let mut st: ContentPath = ctx.data(|d| d.get_temp(content_path_id()))?;
    // Drawn once a frame, by Properties or else by the app.
    let pass = ctx.cumulative_pass_nr();
    let drawn = egui::Id::new("component content path drawn");
    if ctx.data(|d| d.get_temp::<u64>(drawn)) == Some(pass) {
        return None;
    }
    ctx.data_mut(|d| d.insert_temp(drawn, pass));
    let (mut ok, mut cancel, mut browse) = (false, false, false);
    // In the middle layer, so its folder button's file dialog comes up above it.
    egui::Window::new("Content Path")
        .id(content_path_id())
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show_modal(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut st.path).desired_width(360.0));
                // The folder icon (CUE POINTS' import button's).
                browse = crate::icons::small_button(ui, crate::icons::Icon::CueImport, false, true)
                    .on_hover_text("Browse")
                    .clicked();
            });
            ui.add_enabled_ui(!st.path.is_empty(), |ui| {
                ui.checkbox(&mut st.match_size, "Match source dimensions");
            });
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").cancel_clicked();
                ok = ui.button("OK").ok_clicked();
            });
        });
    if ok || cancel {
        ctx.data_mut(|d| d.remove::<ContentPath>(content_path_id()));
        let m = st.match_size && !st.path.is_empty();
        return ok.then_some(PathAnswer::Ok(st.name, st.path, m));
    }
    ctx.data_mut(|d| d.insert_temp(content_path_id(), st));
    browse.then_some(PathAnswer::Browse)
}

fn skin_id() -> egui::Id {
    egui::Id::new("component select skin dialog")
}

/// The Select Skin dialog's state.
#[derive(Clone)]
struct SelectSkin {
    name: String,
    /// The chosen skin's file name, empty for None.
    skin: String,
    /// Custom Skin URL chosen, and its URL.
    custom: bool,
    url: String,
    /// The skin colour and its parameter (`skinBackgroundColor`), if the component has it.
    color: Option<[u8; 3]>,
    color_param: Option<String>,
    /// The skin colour's alpha (`skinBackgroundAlpha`; 1 without it): the preview's coloured
    /// parts take it.
    alpha: f64,
    skins: Vec<String>,
    as3: bool,
}

/// The skins in the settings folder's `FLVPlayback Skins` for the document's ActionScript.
fn skin_files(as3: bool) -> Vec<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::flvplayback_skins(as3).1
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = as3;
        Vec::new()
    }
}

/// Legacy 5.5's Select Skin dialog for FLVPlayback's skin: the Skin menu (None, the skins, then
/// Custom Skin URL), Color (greyed for None and a custom URL, absent in ActionScript 2.0), URL
/// (enabled for Custom Skin URL). OK returns the skin parameter's value (the file name, the URL, or
/// empty for None) and the colour parameter if it changed.
/// The skin parameter, its value and other parameters to set with it.
type SkinAnswer = (String, String, Vec<(String, String)>);

fn skin_dialog(ctx: &egui::Context) -> Option<SkinAnswer> {
    let mut st: SelectSkin = ctx.data(|d| d.get_temp(skin_id()))?;
    let start = st.color;
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("Select Skin")
        .id(skin_id())
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show_modal(ctx, |ui| {
            skin_preview(ui, &st);
            ui.horizontal(|ui| {
                ui.label("Skin:");
                let shown = if st.custom {
                    "Custom Skin URL"
                } else if st.skin.is_empty() {
                    "None"
                } else {
                    st.skin.as_str()
                }
                .to_owned();
                egui::ComboBox::from_id_salt("select skin menu")
                    .width(320.0)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(!st.custom && st.skin.is_empty(), "None")
                            .clicked()
                        {
                            st.custom = false;
                            st.skin.clear();
                        }
                        for sk in st.skins.clone() {
                            if ui
                                .selectable_label(!st.custom && st.skin == sk, &sk)
                                .clicked()
                            {
                                st.custom = false;
                                st.skin = sk;
                            }
                        }
                        ui.separator();
                        if ui.selectable_label(st.custom, "Custom Skin URL").clicked() {
                            st.custom = true;
                        }
                    });
                if st.as3
                    && let Some(c) = &mut st.color
                {
                    let on = !st.custom && !st.skin.is_empty();
                    ui.add_enabled_ui(on, |ui| {
                        ui.label("Color:");
                        crate::swatch_popup::rgb_button(ui, c, crate::swatch_popup::PLAIN, None);
                    });
                }
            });
            ui.add_enabled_ui(st.custom, |ui| {
                ui.horizontal(|ui| {
                    ui.label("URL:");
                    ui.add(egui::TextEdit::singleline(&mut st.url).desired_width(360.0));
                });
            });
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").cancel_clicked();
                ok = ui.button("OK").ok_clicked();
            });
        });
    if ok || cancel {
        ctx.data_mut(|d| d.remove::<SelectSkin>(skin_id()));
        if !ok {
            return None;
        }
        let value = if st.custom { st.url } else { st.skin };
        let mut also = Vec::new();
        if let (Some(n), Some(c)) = (st.color_param, st.color)
            && st.color != start
        {
            also.push((n, format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])));
        }
        return Some((st.name, value, also));
    }
    ctx.data_mut(|d| d.insert_temp(skin_id(), st));
    None
}

/// A skin's preview, for the skin and colour it shows: its SWF played offscreen, cut to what
/// it draws, and its minimum size line (`None` when the skin can't be read).
type SkinPreview = (
    (String, Option<[u8; 3]>),
    Option<(egui::TextureHandle, String)>,
);

/// Select Skin's preview as legacy 5.5 shows it (select-skin-full.png, select-skin-custom.png): on
/// white, the chosen skin as it plays (its video area and controls) and under it "Minimum width:
/// 304   No minimum height"; for None or a custom URL, a grey video area alone. The skin's coloured
/// parts take Color, as FLVPlayback colours them (select-skin-over.png).
fn skin_preview(ui: &mut egui::Ui, st: &SelectSkin) {
    let skin = if st.custom {
        String::new()
    } else {
        st.skin.clone()
    };
    let id = egui::Id::new("select skin preview");
    let mut cached: Option<SkinPreview> = ui.data(|d| d.get_temp(id));
    let key = (skin.clone(), st.color);
    if cached.as_ref().is_none_or(|c| c.0 != key) {
        let made = (!skin.is_empty())
            .then(|| render_skin(ui.ctx(), st.as3, &skin, st.color, st.alpha))
            .flatten();
        cached = Some((key, made));
        ui.data_mut(|d| d.insert_temp(id, cached.clone()));
    }
    let shown = cached.and_then(|c| c.1);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(440.0, 220.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, egui::Color32::WHITE);
    match &shown {
        Some((tex, _)) => {
            let size = tex.size_vec2();
            // About legacy 5.5's size: its video area some 206 points wide.
            let k = (206.0 / size.x).min(190.0 / size.y);
            let r = egui::Rect::from_center_size(rect.center(), size * k);
            p.image(
                tex.id(),
                r,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        None => {
            p.rect_filled(
                egui::Rect::from_center_size(rect.center(), egui::vec2(206.0, 154.0)),
                0.0,
                egui::Color32::from_gray(0x66),
            );
        }
    }
    if let Some((_, line)) = &shown {
        ui.vertical_centered(|ui| ui.label(line));
    }
}

/// The skin file `name` played offscreen (cut to what it draws), its coloured parts in
/// `color`, as a texture, and its minimum size line.
fn render_skin(
    ctx: &egui::Context,
    as3: bool,
    name: &str,
    color: Option<[u8; 3]>,
    alpha: f64,
) -> Option<(egui::TextureHandle, String)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let swf = std::fs::read(crate::flvplayback_skins(as3).0?.join(name)).ok()?;
        let line = ide_command::swc_as3::skin_min_line(ide_command::swc_as3::skin_min_size(&swf));
        let swf = ide_command::swc_as3::skin_preview_movie(&swf, color, alpha).unwrap_or(swf);
        let px = ide_player::offscreen::render_movie(&swf, 550, 400, 3).ok()?;
        let (w, h) = (px.width as usize, px.height as usize);
        let at = |x: usize, y: usize| px.rgba[(y * w + x) * 4 + 3] > 0;
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if at(x, y) {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if x0 >= x1 {
            return None;
        }
        let mut img = egui::ColorImage::filled([x1 - x0, y1 - y0], egui::Color32::TRANSPARENT);
        for y in y0..y1 {
            for x in x0..x1 {
                let c = &px.rgba[(y * w + x) * 4..][..4];
                img.pixels[(y - y0) * (x1 - x0) + (x - x0)] =
                    egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
            }
        }
        let tex = ctx.load_texture(
            format!("skin preview {name} {color:?}"),
            img,
            egui::TextureOptions::LINEAR,
        );
        Some((tex, line))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (ctx, as3, name, color, alpha);
        None
    }
}

fn values_id() -> egui::Id {
    egui::Id::new("component values dialog")
}

/// Legacy 5.5's Values dialog for a Collection parameter: + adds an item (`label<k>`), − removes
/// the selected one, the arrows move it down and up; each item shows its fields' values to edit. OK
/// returns the parameter and its new value.
fn values_dialog(ctx: &egui::Context) -> Option<(String, String)> {
    type State = (String, ide_command::component::Collection, usize);
    let (name, mut c, mut sel): State = ctx.data(|d| d.get_temp(values_id()))?;
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("Values")
        .id(values_id())
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show_modal(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("+").on_hover_text("Add value").clicked() && c.add_item() {
                    sel = c.items.len() - 1;
                }
                let n = c.items.len();
                if ui
                    .add_enabled(sel < n, egui::Button::new("−"))
                    .on_hover_text("Remove value")
                    .clicked()
                {
                    c.items.remove(sel);
                    sel = sel.min(c.items.len().saturating_sub(1));
                }
                if ui
                    .add_enabled(sel + 1 < n, egui::Button::new("⬇"))
                    .on_hover_text("Move down")
                    .clicked()
                {
                    c.items.swap(sel, sel + 1);
                    sel += 1;
                }
                if ui
                    .add_enabled(sel > 0 && sel < n, egui::Button::new("⬆"))
                    .on_hover_text("Move up")
                    .clicked()
                {
                    c.items.swap(sel, sel - 1);
                    sel -= 1;
                }
            });
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_min_size(egui::vec2(220.0, 180.0));
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        egui::Grid::new("values grid")
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new("Name").weak());
                                ui.label(egui::RichText::new("Value").weak());
                                ui.end_row();
                                let fields = c.fields.clone();
                                for (k, it) in c.items.iter_mut().enumerate() {
                                    let head = it.first().cloned().unwrap_or_default();
                                    let b = egui::Button::selectable(sel == k, format!("▾ {head}"));
                                    if ui.add(b.sense(egui::Sense::CLICK)).clicked() {
                                        sel = k;
                                    }
                                    ui.label("");
                                    ui.end_row();
                                    for (f, v) in fields.iter().zip(it.iter_mut()) {
                                        ui.label(format!("    {}", f[0]));
                                        let r = ui.add(
                                            egui::TextEdit::singleline(v).desired_width(110.0),
                                        );
                                        crate::modal::cell(&r, v);
                                        if r.gained_focus() {
                                            sel = k;
                                        }
                                        ui.end_row();
                                    }
                                }
                            });
                    });
            });
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").cancel_clicked();
                ok = ui.button("OK").ok_clicked();
            });
        });
    if ok || cancel {
        ctx.data_mut(|d| d.remove::<State>(values_id()));
        return ok.then(|| (name, c.write()));
    }
    ctx.data_mut(|d| d.insert_temp(values_id(), (name, c, sel)));
    None
}

/// Whether video instance `v`'s item is a video object for ActionScript.
fn video_is_special(doc: &ide_model::Document, v: &ide_model::VideoInstance) -> bool {
    doc.dom
        .media
        .iter()
        .flat_map(ide_model::List::iter)
        .find(|m| m.kind == "DOMVideoItem" && m.name == v.library_item_name)
        .is_some_and(ide_model::LibItem::is_video_object)
}

fn behavior_label(t: &str) -> &'static str {
    match t {
        "graphic" => "Graphic",
        "button" => "Button",
        _ => "Movie Clip",
    }
}

fn report(r: Result<(), String>) {
    if let Err(e) = r {
        eprintln!("properties: {e}");
    }
}

/// A graphic instance's Looping section, as legacy 5.5 shows it: Options (Loop, Play Once, Single
/// Frame) and First (one-based here, zero-based in the document).
fn instance_sections(ui: &mut egui::Ui, s: &mut Session, i: &ide_model::SymbolInstance) {
    use ide_command::symbol::InstanceProp as P;
    if i.symbol_type.as_deref() != Some("graphic") {
        return;
    }
    if !section(ui, "LOOPING") {
        return;
    }
    let cur = i.loop_mode.clone().unwrap_or_else(|| "loop".into());
    let mut l = cur.clone();
    ui.horizontal(|ui| {
        label(ui, "Options:");
        egui::ComboBox::from_id_salt("graphic loop")
            .selected_text(loop_label(&l))
            .show_ui(ui, |ui| {
                for o in ["loop", "play once", "single frame"] {
                    ui.selectable_value(&mut l, o.to_owned(), loop_label(o));
                }
            })
            .response
            .on_hover_text("Options for graphics");
    });
    if l != cur {
        report(s.set_instance(P::Loop(l)));
    }
    let first = i.first_frame.unwrap_or(0) + 1;
    ui.horizontal(|ui| {
        label(ui, "First:");
        let id = crate::kept::owner(s).with("first frame");
        if let Some(f) =
            crate::kept::number(ui, id, first, "First frame", |d| d.range(1..=u32::MAX))
        {
            report(s.set_instance(P::FirstFrame(f - 1)));
        }
    });
}

/// Properties ▸ 3D Position and View (movie clips in ActionScript 3.0 documents): the 3D centre's
/// X, Y, Z; the seen W and H (greyed); the document's perspective angle and vanishing point, with
/// Reset (the vanishing point back to the stage's centre).
fn three_d_section(ui: &mut egui::Ui, s: &mut Session, i: &ide_model::SymbolInstance) {
    // In a motion tween: as it stands at the playhead.
    let here = s
        .three_d_targets()
        .first()
        .and_then(|p| ide_command::motion::posed(&s.doc, p, s.edit_at()));
    let i = match &here {
        Some(ide_model::PageElement::SymbolInstance(i)) => i,
        _ => i,
    };
    let seen = ide_command::three_d::seen_size(&s.doc, i).unwrap_or_default();
    if crate::extlib::as_version(&s.doc) < 3
        || !ide_command::three_d::capable(&ide_model::PageElement::SymbolInstance(i.clone()))
    {
        return;
    }
    fn field(v: &mut f64) -> egui::DragValue<'_> {
        egui::DragValue::new(v)
            .speed(0.5)
            .max_decimals(1)
            .min_decimals(1)
            .update_while_editing(false)
    }
    let small = |ui: &mut egui::Ui, t: &str| {
        ui.add_sized(
            [20.0, 16.0],
            egui::Label::new(egui::RichText::new(t).weak()),
        );
    };
    if !section(ui, "3D POSITION AND VIEW") {
        return;
    }
    let st = s
        .three_d_targets()
        .first()
        .and_then(|p| ide_command::three_d::state_at(&s.doc, p, s.edit_at()))
        .unwrap_or_else(|| ide_command::three_d::state(i));
    let mut c = st.centre;
    let mut to = [None; 3];
    ui.horizontal(|ui| {
        let tips = [
            "Selection 3D X position",
            "Selection 3D Y position",
            "Selection 3D Z position",
        ];
        for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
            small(ui, name);
            if ui.add(field(&mut c[k])).on_hover_text(tips[k]).changed() && c[k] != st.centre[k] {
                to[k] = Some(c[k]);
            }
        }
    });
    if to.iter().any(Option::is_some) {
        let paths = s.three_d_targets();
        match ide_command::three_d::set_position(&s.doc, &paths, s.edit_at(), to) {
            Ok(cmd) => report(s.edit("3D Position", cmd)),
            Err(e) => eprintln!("3D position: {e}"),
        }
    }
    ui.horizontal(|ui| {
        small(ui, "W");
        ui.add_enabled(false, egui::Label::new(format!("{:.1}", seen.0.round())))
            .on_disabled_hover_text("Perspective 3D width");
        small(ui, "H");
        ui.add_enabled(false, egui::Label::new(format!("{:.1}", seen.1.round())))
            .on_disabled_hover_text("Perspective 3D height");
    });
    let angle0 = s.doc.dom.view_angle_3d();
    let mut angle = angle0;
    let mut set_angle = None;
    ui.horizontal(|ui| {
        label(ui, "Perspective angle:");
        if ui
            .add(field(&mut angle).range(1.0..=179.0))
            .on_hover_text("Perspective angle")
            .changed()
            && angle != angle0
        {
            set_angle = Some(angle);
        }
    });
    let v0 = s.doc.dom.vanishing_point_3d();
    let mut v = v0;
    let mut set_v = None;
    ui.label("Vanishing point:");
    ui.horizontal(|ui| {
        small(ui, "X");
        let rx = ui
            .add(field(&mut v.0))
            .on_hover_text("Vanishing point X position");
        small(ui, "Y");
        let ry = ui
            .add(field(&mut v.1))
            .on_hover_text("Vanishing point Y position");
        if (rx.changed() || ry.changed()) && v != v0 {
            set_v = Some(v);
        }
    });
    ui.horizontal(|ui| {
        label(ui, "");
        if ui
            .button("Reset")
            .on_hover_text("Reset vanishing point")
            .clicked()
        {
            set_v = Some((s.doc.dom.width() / 2.0, s.doc.dom.height() / 2.0));
        }
    });
    if (set_angle.is_some() || set_v.is_some())
        && let Some(cmd) = ide_command::three_d::set_perspective(&s.doc, set_angle, set_v)
    {
        report(s.edit("3D Perspective", cmd));
    }
}

/// Display ▸ Visible (movie clips and buttons), above Blending.
pub fn instance_visible(ui: &mut egui::Ui, s: &mut Session, i: &ide_model::SymbolInstance) {
    let mut visible = i.is_visible != Some(false);
    let on = feature_enabled(s, ide_command::publish_settings::Feature::Visible);
    ui.horizontal(|ui| {
        label(ui, "");
        if ui
            .add_enabled(on, egui::Checkbox::new(&mut visible, "Visible"))
            .on_hover_text("Make instance visible or invisible at runtime")
            .changed()
        {
            report(s.set_instance(ide_command::symbol::InstanceProp::Visible(visible)));
        }
    });
}

/// Display ▸ Render, below Blending: Original (No Change), Cache as Bitmap, Export as
/// Bitmap.
pub fn instance_render(ui: &mut egui::Ui, s: &mut Session, i: &ide_model::SymbolInstance) {
    let cur = if i.export_as_bitmap == Some(true) {
        "export"
    } else if i.cache_as_bitmap == Some(true) {
        "cache"
    } else {
        "none"
    };
    let mut r = cur.to_owned();
    ui.horizontal(|ui| {
        label(ui, "Render");
        egui::ComboBox::from_id_salt("instance render")
            .width(ui.available_width() - 8.0)
            .truncate()
            .selected_text(render_label(&r))
            .show_ui(ui, |ui| {
                for o in ["none", "cache", "export"] {
                    ui.selectable_value(&mut r, o.to_owned(), render_label(o));
                }
            })
            .response
            .on_hover_text("Bitmap mode");
    });
    if r != cur {
        // Cache as Bitmap for a player without it: the alert, nothing changed.
        if r == "cache" && !supports(s, ide_command::publish_settings::Feature::CacheAsBitmap) {
            feature_alert(
                ui.ctx(),
                s,
                ide_command::publish_settings::Feature::CacheAsBitmap,
            );
        } else {
            report(s.set_instance(ide_command::symbol::InstanceProp::Render(r)));
        }
        return;
    }
    // Export as Bitmap's and Cache as Bitmap's background:
    // Transparent or Opaque, with the Opaque colour; greyed with Original.
    let export = cur != "none";
    let opaque = i.bits32 == Some(false);
    let mut o = opaque;
    let matte = i.matte();
    let rgb = u32::from_str_radix(matte.trim_start_matches('#'), 16).unwrap_or(0xFF_FFFF);
    let mut col = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
    let mut picked = false;
    ui.horizontal(|ui| {
        label(ui, "");
        ui.add_enabled_ui(export, |ui| {
            egui::ComboBox::from_id_salt("render background")
                .selected_text(if o { "Opaque" } else { "Transparent" })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut o, false, "Transparent");
                    ui.selectable_value(&mut o, true, "Opaque");
                })
                .response
                .on_hover_text("Bitmap background");
        });
        ui.add_enabled_ui(export && opaque, |ui| {
            picked = crate::swatch_popup::rgb_button(
                ui,
                &mut col,
                crate::swatch_popup::PLAIN,
                Some(&s.doc),
            )
            .on_hover_text("Background color")
            .changed();
        });
    });
    if o != opaque {
        report(s.set_instance(ide_command::symbol::InstanceProp::Opaque(o)));
    } else if picked {
        let hex = format!("#{:02X}{:02X}{:02X}", col[0], col[1], col[2]);
        if !hex.eq_ignore_ascii_case(&matte) {
            report(s.set_instance(ide_command::symbol::InstanceProp::Matte(hex)));
        }
    }
}

/// A button's Tracking section: Track as Button or Track as Menu Item.
pub fn instance_tracking(ui: &mut egui::Ui, s: &mut Session, i: &ide_model::SymbolInstance) {
    if i.symbol_type.as_deref() != Some("button") {
        return;
    }
    if !section(ui, "TRACKING") {
        return;
    }
    let cur = i.track_as_menu == Some(true);
    let mut m = cur;
    ui.horizontal(|ui| {
        label(ui, "Options:");
        egui::ComboBox::from_id_salt("button tracking")
            .selected_text(if m {
                "Track as Menu Item"
            } else {
                "Track as Button"
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut m, false, "Track as Button");
                ui.selectable_value(&mut m, true, "Track as Menu Item");
            })
            .response
            .on_hover_text("Options for buttons");
    });
    if m != cur {
        report(s.set_instance(ide_command::symbol::InstanceProp::TrackAsMenu(m)));
    }
}

fn loop_label(l: &str) -> &'static str {
    match l {
        "play once" => "Play Once",
        "single frame" => "Single Frame",
        _ => "Loop",
    }
}

fn render_label(r: &str) -> &'static str {
    match r {
        "cache" => "Cache as Bitmap",
        "export" => "Export as Bitmap",
        _ => "Original (No Change)",
    }
}

/// Properties ▸ Color Effect: the instance's style (None, Brightness, Tint, Alpha,
/// Advanced) and its settings. Changes apply when a slider is let go or a field left.
fn color_effect(ui: &mut egui::Ui, s: &mut Session, inst: &ide_model::SymbolInstance) {
    use ide_command::color_effect::Effect;
    if !section(ui, "COLOR EFFECT") {
        return;
    }
    let cur = Effect::of(inst.color.as_ref().and_then(|w| w.get()));
    let style = match &cur {
        Effect::None => "None",
        Effect::Brightness(_) => "Brightness",
        Effect::Tint(..) => "Tint",
        Effect::Alpha(_) => "Alpha",
        Effect::Advanced { .. } => "Advanced",
    };
    let mut set: Option<Effect> = None;
    ui.horizontal(|ui| {
        ui.label("Style:");
        egui::ComboBox::from_id_salt("color-effect-style")
            .selected_text(style)
            .show_ui(ui, |ui| {
                for (name, e) in [
                    ("None", Effect::None),
                    ("Brightness", Effect::Brightness(0.0)),
                    ("Tint", Effect::Tint("#000000".into(), 0.0)),
                    ("Alpha", Effect::Alpha(100.0)),
                    (
                        "Advanced",
                        Effect::Advanced {
                            percent: [100.0; 4],
                            offset: [0.0; 4],
                        },
                    ),
                ] {
                    if ui.selectable_label(style == name, name).clicked() && style != name {
                        set = Some(e);
                    }
                }
            })
            .response
            .on_hover_text("Color styles");
    });
    // A slider or field applies when let go, Enter is pressed or the field left.
    let id = crate::kept::owner(s).with("color effect");
    match &cur {
        Effect::Brightness(b) => {
            let tip = "Brightness amount";
            if let Some(v) = crate::kept::slider(ui, id, *b, -100.0..=100.0, " %", tip) {
                set = Some(Effect::Brightness(v));
            }
        }
        Effect::Alpha(a) => {
            let tip = "Alpha amount";
            if let Some(v) = crate::kept::slider(ui, id, *a, 0.0..=100.0, " %", tip) {
                set = Some(Effect::Alpha(v));
            }
        }
        Effect::Tint(c, amount) => {
            let rgb = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
            let mut col = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
            let hex = |c: [u8; 3]| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
            ui.horizontal(|ui| {
                // Legacy 5.5's Tint pop-up shows Alpha too; a tint has none to keep.
                let r = crate::swatch_popup::rgb_button(
                    ui,
                    &mut col,
                    crate::swatch_popup::ALPHA,
                    Some(&s.doc),
                )
                .on_hover_text("Tint color");
                if r.changed() && !hex(col).eq_ignore_ascii_case(c) {
                    set = Some(Effect::Tint(hex(col), *amount));
                }
                let tip = "Tint amount";
                if let Some(v) = crate::kept::slider(ui, id, *amount, 0.0..=100.0, " %", tip) {
                    set = Some(Effect::Tint(c.clone(), v));
                }
            });
            // Red, Green and Blue: the tint colour's components.
            let tips = ["Red color", "Green color", "Blue color"];
            for (k, name) in ["Red:", "Green:", "Blue:"].into_iter().enumerate() {
                ui.horizontal(|ui| {
                    label(ui, name);
                    ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(40.0);
                    let v = f64::from(col[k]);
                    if let Some(v) =
                        crate::kept::slider(ui, id.with(name), v, 0.0..=255.0, "", tips[k])
                    {
                        col[k] = v as u8;
                        set = Some(Effect::Tint(hex(col), *amount));
                    }
                });
            }
        }
        Effect::Advanced { percent, offset } => {
            let (mut p, mut o) = (*percent, *offset);
            let mut changed = false;
            egui::Grid::new("color-advanced")
                .num_columns(3)
                .show(ui, |ui| {
                    for (k, name) in ["Red", "Green", "Blue", "Alpha"].into_iter().enumerate() {
                        ui.label(name);
                        let mut field = |v: &mut f64, end: f64, suffix: &str, tip: String| {
                            let id = id.with(&tip);
                            let cur = v.clamp(-end, end);
                            if let Some(n) = crate::kept::number(ui, id, cur, &tip, |d| {
                                d.range(-end..=end).suffix(suffix)
                            }) {
                                *v = n;
                                changed = true;
                            }
                        };
                        field(&mut p[k], 100.0, " %", format!("{name} %"));
                        field(&mut o[k], 255.0, "", format!("{name} Offset"));
                        ui.end_row();
                    }
                });
            if changed {
                set = Some(Effect::Advanced {
                    percent: p,
                    offset: o,
                });
            }
        }
        Effect::None => {}
    }
    if let Some(e) = set
        && let Err(e) = s.set_color_effect(e)
    {
        log::warn!("Color Effect: {e}");
    }
}

/// Rectangle Options (corner radii, locked together or not) or Oval Options (start and
/// end angles, inner radius, close path), as the Properties panel shows them. Returns
/// whether anything changed.
/// FILL AND STROKE, as legacy 5.5's Properties panel shows it for primitives and drawing objects:
/// the selection's own stroke and fill (the first selected one's shown), the stroke's weight,
/// style, caps and joins. Each change goes onto every selected primitive and drawing object; the
/// toolbar keeps its own.
fn fill_stroke(ui: &mut egui::Ui, s: &mut Session) {
    use ide_command::restyle::Change;
    // Selected parts of raw shapes, else the selected primitives and drawing objects.
    let parts = s.selection.is_empty() && !s.parts.is_empty();
    let ers = s.restylable_selection();
    let (fill, stroke) = if parts {
        let (f, k) = s.part_paints();
        if f.is_none() && k.is_none() {
            return;
        }
        (f, k)
    } else {
        let Some(&first) = ers.first() else { return };
        let Some(p) = ide_command::restyle::paints_of(&s.doc, &s.path(first)) else {
            return;
        };
        p
    };
    // Only primitives can lose (or gain) a fill or stroke.
    let primitives = !parts
        && ers.iter().all(|er| {
            matches!(
                ide_command::element(&s.doc, &s.path(*er)),
                Some(ide_model::PageElement::Primitive(_))
            )
        });
    let (new_fill, new_stroke) = fill_stroke_ui(ui, s, &fill, &stroke, primitives, true, true);
    let (label, merge) = match (&new_fill, &new_stroke) {
        (Change::Keep, Change::Keep) => return,
        (f, Change::Keep) => ("Fill", matches!(f, Change::Set(_))),
        // A new style (Hairline included): legacy 5.5's "Stroke Style".
        (Change::Keep, Change::Set(p))
            if stroke
                .as_ref()
                .is_some_and(|k| k.style != p.style || k.more.hairline != p.more.hairline) =>
        {
            ("Stroke Style", false)
        }
        (Change::Keep, k) => ("Stroke", matches!(k, Change::Set(_))),
        _ => ("Fill and Stroke", false),
    };
    let r = if parts {
        s.restyle_parts(&new_fill, &new_stroke, label, merge)
    } else {
        s.restyle(&ers, &new_fill, &new_stroke, label, merge)
    };
    if let Err(e) = r {
        eprintln!("fill and stroke: {e}");
    }
    // A fill picked here becomes the toolbar's too, as legacy 5.5's (a gradient picked for a
    // selected shape).
    match new_fill {
        Change::Set(f) => s.fill = Some(f),
        Change::Clear => s.fill = None,
        Change::Keep => {}
    }
}

/// The FILL AND STROKE section's widgets for `fill` and `stroke`: what they were changed to.
/// `toggles`: a fill or stroke can be switched on and off; `fill_on` / `stroke_on`: greyed when not
/// (a tool that doesn't use it, as legacy 5.5 shows it).
fn fill_stroke_ui(
    ui: &mut egui::Ui,
    s: &Session,
    fill: &Option<ide_geom::xfl::Paint>,
    stroke: &Option<ide_geom::xfl::Pen>,
    toggles: bool,
    fill_on: bool,
    stroke_on: bool,
) -> (
    ide_command::restyle::Change<ide_geom::xfl::Paint>,
    ide_command::restyle::Change<ide_geom::xfl::Pen>,
) {
    use ide_command::restyle::Change;
    use ide_geom::xfl::{Paint, Pen};
    let (fill, stroke) = (fill.clone(), stroke.clone());
    let primitives = toggles;
    let mut new_fill: Change<Paint> = Change::Keep;
    let mut new_stroke: Change<Pen> = Change::Keep;
    if !section(ui, "FILL AND STROKE") {
        return (new_fill, new_stroke);
    }
    ui.push_id("props-fill-stroke", |ui| {
        // Stroke and fill colour: legacy 5.5's swatches and their pop-up. Only primitives can lose
        // (or gain) a fill or stroke, so No Color is offered for them only.
        let kind = crate::swatch_popup::Kind {
            no_color: primitives,
            ..crate::swatch_popup::FILL
        };
        let size = egui::vec2(36.0, 16.0);
        ui.add_enabled_ui(stroke_on, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [90.0, 16.0],
                    egui::Label::new(egui::RichText::new("Stroke color").weak()),
                );
                let face = crate::swatch_popup::face_of(stroke.as_ref().map(|p| &p.paint));
                let (r, pick) = crate::swatch_popup::button(ui, face, kind, Some(&s.doc), size);
                r.on_hover_text("Stroke color");
                if let Some(p) = pick {
                    // A new stroke takes the toolbar's weight and style.
                    let base = stroke.as_ref().or(s.stroke_like());
                    new_stroke = match crate::swatch_popup::stroke_of(&p, base) {
                        Some(k) => Change::Set(k),
                        None => Change::Clear,
                    };
                }
            })
        });
        ui.add_enabled_ui(fill_on, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [90.0, 16.0],
                    egui::Label::new(egui::RichText::new("Fill color").weak()),
                );
                let face = crate::swatch_popup::face_of(fill.as_ref());
                let (r, pick) = crate::swatch_popup::button(ui, face, kind, Some(&s.doc), size);
                r.on_hover_text("Fill color");
                if let Some(p) = pick {
                    new_fill = match crate::swatch_popup::fill_of(&p) {
                        Some(f) => Change::Set(f),
                        None => Change::Clear,
                    };
                }
            })
        });
        if let Some(pen) = &stroke {
            ui.add_enabled_ui(stroke_on, |ui| {
                let mut p = pen.clone();
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [90.0, 16.0],
                        egui::Label::new(egui::RichText::new("Stroke").weak()),
                    );
                    // A slider and its field, as legacy 5.5's, sized to the panel.
                    let field = 52.0;
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - field - ui.spacing().item_spacing.x).max(40.0);
                    crate::color::weight_field(ui, &mut p, true);
                });
                crate::color::stroke_style(ui, &mut p);
                // Scale and Hinting, as legacy 5.5's panel has them (piShapeDrawing).
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [90.0, 16.0],
                        egui::Label::new(egui::RichText::new("Scale").weak()),
                    );
                    let opts = [
                        (None, "Normal"),
                        (Some("horizontal"), "Horizontal"),
                        (Some("vertical"), "Vertical"),
                        (Some("none"), "None"),
                    ];
                    let cur = p.more.scale.clone();
                    let shown = opts
                        .iter()
                        .find(|(k, _)| k.map(str::to_owned) == cur)
                        .map_or("Normal", |(_, n)| *n);
                    egui::ComboBox::from_id_salt("stroke scale")
                        .width(84.0)
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for (k, n) in opts {
                                let k = k.map(str::to_owned);
                                if ui.selectable_label(cur == k, n).clicked() {
                                    p.more.scale = k;
                                }
                            }
                        })
                        .response
                        .on_hover_text("Contain stroke scaling in the player");
                });
                ui.horizontal(|ui| {
                    ui.add_space(90.0 + ui.spacing().item_spacing.x);
                    ui.checkbox(&mut p.more.hinting, "Hinting").on_hover_text(
                        "Keep stroke anchors on full pixels to prevent blurry lines",
                    );
                });
                let combo = |ui: &mut egui::Ui,
                             label: &str,
                             v: &mut Option<String>,
                             opts: &[(&str, &str)],
                             tip: &str| {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [90.0, 16.0],
                            egui::Label::new(egui::RichText::new(label).weak()),
                        );
                        let cur = v.clone().unwrap_or_else(|| "round".into());
                        let shown = opts
                            .iter()
                            .find(|(k, _)| *k == cur)
                            .map_or("Round", |(_, n)| *n);
                        egui::ComboBox::from_id_salt(label)
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for (k, n) in opts {
                                    if ui.selectable_label(cur == *k, *n).clicked() {
                                        // Round is the default and isn't written.
                                        *v = (*k != "round").then(|| (*k).to_owned());
                                    }
                                }
                            })
                            .response
                            .on_hover_text(tip);
                    });
                };
                combo(
                    ui,
                    "Cap",
                    &mut p.caps,
                    &[("none", "None"), ("round", "Round"), ("square", "Square")],
                    "Set the style for a path end",
                );
                combo(
                    ui,
                    "Join",
                    &mut p.joints,
                    &[("miter", "Miter"), ("round", "Round"), ("bevel", "Bevel")],
                    "Define how two path segments meet",
                );
                // Miter: its limit, for miter joins (3 unless set).
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [90.0, 16.0],
                        egui::Label::new(egui::RichText::new("Miter").weak()),
                    );
                    let mut m = p.more.miter.unwrap_or(3.0);
                    let r = ui
                        .add_enabled(
                            p.joints.as_deref() == Some("miter"),
                            egui::DragValue::new(&mut m)
                                .range(0.0..=60.0)
                                .speed(0.1)
                                .max_decimals(2),
                        )
                        .on_hover_text("Control the sharpness of miter joins");
                    if r.changed() {
                        p.more.miter = (m != 3.0).then_some(m);
                    }
                });
                if &p != pen && matches!(new_stroke, Change::Keep) {
                    new_stroke = Change::Set(p);
                }
            });
        }
    });
    if !fill_on {
        new_fill = Change::Keep;
    }
    if !stroke_on {
        new_stroke = Change::Keep;
    }
    (new_fill, new_stroke)
}

fn primitive_options(
    ui: &mut egui::Ui,
    o: &mut ide_command::primitive::Options,
    oval: bool,
) -> bool {
    let before = *o;
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(if oval {
            "OVAL OPTIONS"
        } else {
            "RECTANGLE OPTIONS"
        })
        .small()
        .strong(),
    );
    let field = |ui: &mut egui::Ui,
                 label: &str,
                 v: &mut f64,
                 range: std::ops::RangeInclusive<f64>,
                 tip: &str| {
        ui.horizontal(|ui| {
            ui.add_sized(
                [90.0, 16.0],
                egui::Label::new(egui::RichText::new(label).weak()),
            );
            ui.add(
                egui::DragValue::new(v)
                    .range(range)
                    .speed(0.5)
                    .max_decimals(2),
            )
            .on_hover_text(tip);
        });
    };
    if oval {
        field(
            ui,
            "Start angle",
            &mut o.start,
            0.0..=360.0,
            "Oval start angle",
        );
        field(ui, "End angle", &mut o.end, 0.0..=360.0, "Oval end angle");
        field(
            ui,
            "Inner radius",
            &mut o.inner,
            0.0..=99.0,
            "Oval inner radius",
        );
        ui.checkbox(&mut o.close, "Close path")
            .on_hover_text("Close path");
    } else if o.lock {
        field(
            ui,
            "Corner radius",
            &mut o.radii[0],
            -9999.0..=9999.0,
            "Rectangle corner radius",
        );
        o.radii = [o.radii[0]; 4];
    } else {
        for (i, label) in ["Top left", "Top right", "Bottom right", "Bottom left"]
            .into_iter()
            .enumerate()
        {
            field(
                ui,
                label,
                &mut o.radii[i],
                -9999.0..=9999.0,
                "Rectangle corner radius",
            );
        }
    }
    ui.horizontal(|ui| {
        if !oval {
            let icon = if o.lock {
                crate::icons::Icon::ConstrainOn
            } else {
                crate::icons::Icon::ConstrainOff
            };
            if crate::icons::small_button(ui, icon, false, true)
                .on_hover_text("Lock corner radius controls to one control")
                .clicked()
            {
                o.lock = !o.lock;
            }
        }
        if ui
            .button("Reset")
            .on_hover_text("Reset controls to default values")
            .clicked()
        {
            *o = ide_command::primitive::Options {
                lock: o.lock,
                ..Default::default()
            };
        }
    });
    *o != before
}

/// What the text settings show: the characters being edited (at the caret or the start of
/// the selection), else the first selected field, else the Text tool's settings.
pub(crate) fn text_state(s: &Session) -> (ide_command::text::Field, ide_model::element::TextAttrs) {
    let of = |t: &ide_model::Text, at: usize| {
        let cs = ide_command::text::chars(t);
        let a = cs
            .get(at.saturating_sub(1).min(cs.len().saturating_sub(1)))
            .map(|c| c.1.clone())
            .or_else(|| {
                t.text_runs
                    .iter()
                    .flat_map(|l| l.iter())
                    .find_map(|r| r.text_attrs.as_ref().and_then(|w| w.get()).cloned())
            })
            .unwrap_or_default();
        (ide_command::text::Field::of(t), a)
    };
    // A selection shows its first character's settings; a caret, the character before it.
    if let (Some(t), Some((a, b))) = (s.edited_text(), s.text_range()) {
        return of(t, if b > a { a + 1 } else { a.max(1) });
    }
    for er in &s.selection {
        if let Some(ide_model::PageElement::Text(t)) = ide_command::element(&s.doc, &s.path(*er)) {
            return of(t, 1);
        }
    }
    (s.text_tool.field.clone(), s.text_tool.attrs.clone())
}

fn label(ui: &mut egui::Ui, text: &str) {
    ui.add_sized(
        [90.0, 16.0],
        egui::Label::new(egui::RichText::new(text).weak()),
    );
}

/// A change to character or paragraph attributes.
type AttrChange = Box<dyn Fn(&mut ide_model::element::TextAttrs)>;

/// The text settings: the header (instance name, engine, type, orientation), then with
/// `between` the selection's position and size, then character, paragraph and options.
fn text_props(ui: &mut egui::Ui, s: &mut Session, between: bool) -> Option<Act> {
    use ide_command::text::Kind;
    let mut act = None;
    let (field, a) = text_state(s);
    let mut f = field.clone();
    // One header, as legacy 5.5's: a large T, then the instance name (dynamic and input text; "Text
    // Tool" for the tool with nothing selected), the text engine (Classic Text; TLF Text isn't
    // SplashCraft's), the type and the orientation button (static text only).
    let tool_only = s.text_edit.is_none() && s.selection.is_empty();
    ui.horizontal(|ui| {
        ui.add_sized(
            [36.0, 36.0],
            egui::Label::new(
                egui::RichText::new("T")
                    .size(26.0)
                    .color(ui.visuals().strong_text_color()),
            ),
        );
        ui.vertical(|ui| {
            if tool_only {
                ui.label("Text Tool");
            } else if f.kind != Kind::Static {
                let id = crate::kept::owner(s);
                if let Some(n) =
                    crate::kept::instance_name(ui, id, f.name.as_deref(), "Instance name", 180.0)
                {
                    f.name = (!n.is_empty()).then_some(n);
                }
            }
            egui::ComboBox::from_id_salt("text engine")
                .width(180.0)
                .selected_text("Classic Text")
                .show_ui(ui, |ui| {
                    ui.add_enabled(false, egui::Button::selectable(false, "TLF Text"));
                    let _ = ui.selectable_label(true, "Classic Text");
                })
                .response
                .on_hover_text("Text engine");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("text kind")
                    .width(118.0)
                    .selected_text(match f.kind {
                        Kind::Static => "Static Text",
                        Kind::Dynamic => "Dynamic Text",
                        Kind::Input => "Input Text",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut f.kind, Kind::Static, "Static Text");
                        ui.selectable_value(&mut f.kind, Kind::Dynamic, "Dynamic Text");
                        ui.selectable_value(&mut f.kind, Kind::Input, "Input Text");
                    })
                    .response
                    .on_hover_text("Text type");
                // The orientation button's menu, as legacy 5.5 labels it; greyed for dynamic and
                // input text.
                let choices = [
                    (None, "Horizontal"),
                    (Some("vertical right to left"), "Vertical"),
                    (Some("vertical left to right"), "Vertical, left to right"),
                ];
                let cur = choices
                    .iter()
                    .find(|c| c.0 == f.orientation.as_deref())
                    .map_or("Horizontal", |c| c.1);
                ui.add_enabled_ui(f.kind == Kind::Static, |ui| {
                    egui::ComboBox::from_id_salt("text orientation")
                        .width(52.0)
                        .selected_text(if cur == "Horizontal" { "⇥" } else { "⤓" })
                        .show_ui(ui, |ui| {
                            for (v, l) in choices {
                                if ui
                                    .selectable_label(f.orientation.as_deref() == v, l)
                                    .clicked()
                                {
                                    f.orientation = v.map(str::to_owned);
                                }
                            }
                        })
                        .response
                        .on_hover_text("Change orientation of text");
                });
            });
        });
    });
    // Then POSITION AND SIZE for a selected text field (selection's, without its heading).
    if between {
        act = selection(ui, s);
    }

    let mut change: Option<AttrChange> = None;
    // Character.
    if section(ui, "CHARACTER") {
        let face_name = a.face.clone().unwrap_or_else(|| "Times New Roman".into());
        let face = s.renderer.fonts().and_then(|db| {
            db.find(&face_name, a.bold == Some(true), a.italic == Some(true))
                .cloned()
        });
        let family = shown_family(&face_name, face.as_ref());
        let special = special_fonts(s);
        if let Some(db) = s.renderer.fonts().cloned() {
            ui.horizontal(|ui| {
                label(ui, "Family");
                if let Some(t) = typed_box(ui, "text family", &family, true, "Set the font family")
                    && let Some(f) = typed_family(&db, &special, &t)
                    && f != family
                {
                    change = Some(set_face(first_face(&db, &f)));
                }
                egui::ComboBox::from_id_salt("text family")
                    .selected_text("")
                    .width(18.0)
                    .height(300.0)
                    .show_ui(ui, |ui| {
                        let scroll = just_opened(ui.ctx(), "text family list");
                        if let Some(f) = font_list(ui, &db, &special, &family, scroll) {
                            change = Some(set_face(f));
                        }
                    })
                    .response
                    .on_hover_text("Set the font family");
            });
            ui.horizontal(|ui| {
                label(ui, "Style");
                let cur = face.as_ref().map_or(String::new(), |f| f.style.clone());
                egui::ComboBox::from_id_salt("text style")
                    .width(96.0)
                    .selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for st in db.styles(&family) {
                            if ui.selectable_label(st.style == cur, &st.style).clicked() {
                                let ps = st.postscript.clone();
                                change = Some(Box::new(move |x| {
                                    x.face = Some(ps.clone());
                                    x.bold = None;
                                    x.italic = None;
                                }));
                            }
                        }
                    })
                    .response
                    .on_hover_text("Set the font style");
            });
            // Embed…: Font Embedding (legacy 5.5 has it beside Style).
            ui.horizontal(|ui| {
                label(ui, "");
                if ui
                    .button("Embed...")
                    .on_hover_text("Set font embedding options")
                    .clicked()
                {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(egui::Id::new("text embed"), true));
                }
            });
        } else {
            row(ui, "Family", face_name.as_str());
        }
        ui.horizontal(|ui| {
            label(ui, "Size");
            let mut v = a.size.unwrap_or(12.0);
            if ui
                .add(
                    egui::DragValue::new(&mut v)
                        .range(0.0..=2500.0)
                        .speed(0.2)
                        .fixed_decimals(1)
                        .suffix(" pt"),
                )
                .on_hover_text("Select point size")
                .changed()
            {
                change = Some(Box::new(move |x| x.size = Some(v)));
            }
            ui.label(egui::RichText::new("Letter spacing").weak());
            let mut v = a.letter_spacing.unwrap_or(0.0);
            if ui
                .add(
                    egui::DragValue::new(&mut v)
                        .range(-60.0..=60.0)
                        .speed(0.1)
                        .fixed_decimals(1),
                )
                .on_hover_text("Select tracking amount in points")
                .changed()
            {
                change = Some(Box::new(move |x| x.letter_spacing = Some(v)));
            }
        });
        ui.horizontal(|ui| {
            label(ui, "Color");
            let hex = a.fill_color.clone().unwrap_or_else(|| "#000000".into());
            let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
            let mut rgb = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
            if crate::swatch_popup::rgb_button(
                ui,
                &mut rgb,
                crate::swatch_popup::ALPHA,
                Some(&s.doc),
            )
            .on_hover_text("Text (fill) color")
            .changed()
            {
                let c = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                change = Some(Box::new(move |x| x.fill_color = Some(c.clone())));
            }
            let mut k = a.auto_kern != Some(false);
            if ui
                .checkbox(&mut k, "Auto kern")
                .on_hover_text("Auto kern")
                .changed()
            {
                change = Some(Box::new(move |x| x.auto_kern = Some(k)));
            }
            // Vertical text: characters turned 90° (legacy 5.5's Rotation button).
            if f.orientation.is_some() {
                let mut r = a.rotation == Some(true);
                if ui
                    .checkbox(&mut r, "Rotate")
                    .on_hover_text("Rotate")
                    .changed()
                {
                    change = Some(Box::new(move |x| x.rotation = Some(r)));
                }
            }
        });
        // Legacy 5.5's menu, in its order; Custom anti-alias opens its dialog with the field's
        // numbers, OK sets the mode and them, Cancel changes nothing.
        let aa_dialog = egui::Id::new("custom anti-alias dialog");
        ui.horizontal(|ui| {
            label(ui, "Anti-alias");
            let custom = ide_command::text::CUSTOM_AA;
            let modes = [
                (Some("device"), "Use device fonts"),
                (Some("bitmap"), "Bitmap text [no anti-alias]"),
                (Some("standard"), "Anti-alias for animation"),
                (None, "Anti-alias for readability"),
                (Some(custom), "Custom anti-alias"),
            ];
            // A player without readability or custom anti-alias shows them as animation's; picking
            // one gives the alert.
            let readable = supports(s, ide_command::publish_settings::Feature::ReadableText);
            let shown: Option<&'static str> = match f.render_mode.as_deref() {
                None | Some(ide_command::text::CUSTOM_AA) if !readable => Some("standard"),
                m => modes.iter().find(|x| x.0 == m).and_then(|x| x.0),
            };
            let cur = modes
                .iter()
                .find(|m| m.0 == shown)
                .map_or("Anti-alias for readability", |m| m.1);
            egui::ComboBox::from_id_salt("text aa")
                .selected_text(cur)
                .show_ui(ui, |ui| {
                    for (v, l) in modes {
                        if ui.selectable_label(shown == v, l).clicked() {
                            if !readable && (v.is_none() || v == Some(custom)) {
                                if shown != v {
                                    feature_alert(
                                        ui.ctx(),
                                        s,
                                        ide_command::publish_settings::Feature::ReadableText,
                                    );
                                }
                            } else if v == Some(custom) {
                                let start = f.custom_aa;
                                ui.data_mut(|d| d.insert_temp(aa_dialog, start));
                            } else {
                                f.render_mode = v.map(str::to_owned);
                            }
                        }
                    }
                })
                .response
                .on_hover_text("Font rendering method");
        });
        if let Some((mut th, mut sh)) = ui.data(|d| d.get_temp::<(f64, f64)>(aa_dialog)) {
            let (mut ok, mut cancel) = (false, false);
            egui::Window::new("Custom Anti-Aliasing")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .order(egui::Order::Foreground)
                .show_modal(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        egui::Grid::new("custom aa grid").show(ui, |ui| {
                            ui.label("Thickness:");
                            ui.add(
                                egui::DragValue::new(&mut th)
                                    .range(-200.0..=200.0)
                                    .max_decimals(2),
                            );
                            ui.end_row();
                            ui.label("Sharpness:");
                            ui.add(
                                egui::DragValue::new(&mut sh)
                                    .range(-400.0..=400.0)
                                    .max_decimals(2),
                            );
                            ui.end_row();
                        });
                        ui.add_space(16.0);
                        ui.vertical(|ui| {
                            ok = ui.button("OK").ok_clicked();
                            cancel = ui.button("Cancel").cancel_clicked();
                        });
                    });
                    ui.label("ActionScript parameters:");
                    let (inside, outside) = ide_command::text::custom_aa_cutoffs(th, sh);
                    egui::Grid::new("custom aa cutoffs").show(ui, |ui| {
                        ui.label("Inside Cutoff:");
                        ui.label(format!("{inside}"));
                        ui.end_row();
                        ui.label("Outside Cutoff:");
                        ui.label(format!("{outside}"));
                        ui.end_row();
                    });
                });
            if cancel {
                ui.data_mut(|d| d.remove::<(f64, f64)>(aa_dialog));
            } else if ok {
                ui.data_mut(|d| d.remove::<(f64, f64)>(aa_dialog));
                f.render_mode = Some(ide_command::text::CUSTOM_AA.to_owned());
                f.custom_aa = (
                    ide_command::text::custom_aa_value(th, false),
                    ide_command::text::custom_aa_value(sh, true),
                );
            } else {
                ui.data_mut(|d| d.insert_temp(aa_dialog, (th, sh)));
            }
        }
    }

    // Paragraph.
    if section(ui, "PARAGRAPH") {
        ui.horizontal(|ui| {
            label(ui, "Format");
            let cur = a.alignment.clone().unwrap_or_else(|| "left".into());
            use crate::icons::Icon;
            for (v, icon, tip) in [
                ("left", Icon::TextAlignLeft, "Align left"),
                ("center", Icon::TextAlignCenter, "Align center"),
                ("right", Icon::TextAlignRight, "Align right"),
                ("justify", Icon::TextJustify, "Justify"),
            ] {
                if crate::icons::small_button(ui, icon, cur == v, true)
                    .on_hover_text(tip)
                    .clicked()
                {
                    change = Some(Box::new(move |x| x.alignment = Some(v.to_owned())));
                }
            }
        });
        ui.horizontal(|ui| {
            label(ui, "Spacing");
            crate::icons::glyph(ui, crate::icons::Icon::TextIndent, "Indent");
            let mut v = a.indent.unwrap_or(0.0);
            if ui
                .add(
                    egui::DragValue::new(&mut v)
                        .range(-720.0..=720.0)
                        .speed(0.2)
                        .fixed_decimals(1)
                        .suffix(" px"),
                )
                .on_hover_text("Indentation")
                .changed()
            {
                change = Some(Box::new(move |x| x.indent = Some(v)));
            }
            crate::icons::glyph(ui, crate::icons::Icon::LineSpacing, "Line spacing");
            let mut v = a.line_spacing.unwrap_or(2.0);
            if ui
                .add(
                    egui::DragValue::new(&mut v)
                        .range(-360.0..=720.0)
                        .speed(0.2)
                        .fixed_decimals(1)
                        .suffix(" pt"),
                )
                .on_hover_text("Line Spacing")
                .changed()
            {
                change = Some(Box::new(move |x| x.line_spacing = Some(v)));
            }
        });
        ui.horizontal(|ui| {
            label(ui, "Margins");
            crate::icons::glyph(ui, crate::icons::Icon::MarginLeft, "Left margin");
            let mut v = a.left_margin.unwrap_or(0.0);
            if ui
                .add(
                    egui::DragValue::new(&mut v)
                        .range(0.0..=720.0)
                        .speed(0.2)
                        .fixed_decimals(1)
                        .suffix(" px"),
                )
                .on_hover_text("Left Margin")
                .changed()
            {
                change = Some(Box::new(move |x| x.left_margin = Some(v)));
            }
            crate::icons::glyph(ui, crate::icons::Icon::MarginRight, "Right margin");
            let mut v = a.right_margin.unwrap_or(0.0);
            if ui
                .add(
                    egui::DragValue::new(&mut v)
                        .range(0.0..=720.0)
                        .speed(0.2)
                        .fixed_decimals(1)
                        .suffix(" px"),
                )
                .on_hover_text("Right Margin")
                .changed()
            {
                change = Some(Box::new(move |x| x.right_margin = Some(v)));
            }
        });
        if f.kind != Kind::Static {
            ui.horizontal(|ui| {
                label(ui, "Behavior");
                egui::ComboBox::from_id_salt("text line type")
                    .selected_text(match f.line_type.as_str() {
                        "multiline" => "Multiline",
                        "multiline no wrap" => "Multiline no wrap",
                        "password" => "Password",
                        _ => "Single line",
                    })
                    .show_ui(ui, |ui| {
                        // Input text can also be a password field (legacy 5.5's Behavior).
                        let password = (f.kind == Kind::Input).then_some(("password", "Password"));
                        for (v, l) in [
                            ("single line", "Single line"),
                            ("multiline", "Multiline"),
                            ("multiline no wrap", "Multiline no wrap"),
                        ]
                        .into_iter()
                        .chain(password)
                        {
                            ui.selectable_value(&mut f.line_type, v.to_owned(), l);
                        }
                    })
                    .response
                    .on_hover_text("Line type");
            });
        }
        ui.horizontal(|ui| {
            // As legacy 5.5: three toggles in the Character section's row of icons.
            use crate::icons::{Icon, small_button};
            label(ui, "Options");
            if f.kind != Kind::Input
                && small_button(ui, Icon::TextSelectable, f.selectable, true)
                    .on_hover_text("Selectable")
                    .clicked()
            {
                f.selectable = !f.selectable;
            }
            if f.kind != Kind::Static {
                if small_button(ui, Icon::TextHtml, f.html, true)
                    .on_hover_text("Render text as HTML")
                    .clicked()
                {
                    f.html = !f.html;
                }
                if small_button(ui, Icon::TextBorder, f.border, true)
                    .on_hover_text("Show border around text")
                    .clicked()
                {
                    f.border = !f.border;
                }
            }
            // Superscript and Subscript, after a gap (legacy 5.5 has them on the right).
            ui.add_space(16.0);
            {
                let pos = a.character_position.clone().unwrap_or_default();
                for (v, text, hover) in [
                    ("superscript", "T¹", "Toggle the superscript"),
                    ("subscript", "T₁", "Toggle the subscript"),
                ] {
                    // Static text only: legacy 5.5 greys them for dynamic and input text, whose
                    // characters can't take a position.
                    if ui
                        .add_enabled(
                            f.kind == Kind::Static,
                            egui::Button::selectable(pos == v, text),
                        )
                        .on_hover_text(hover)
                        .clicked()
                    {
                        let on = pos != v;
                        change = Some(Box::new(move |x| {
                            x.character_position = on.then(|| v.to_owned());
                        }));
                    }
                }
            }
        });
    }
    // OPTIONS, as legacy 5.5's: Link and Target on static and dynamic text (the run's `url` and
    // `target`), Variable on dynamic and input text: in ActionScript 3.0 documents greyed and empty
    // whatever the field holds.
    if section(ui, "OPTIONS") {
        if f.kind != Kind::Input {
            ui.horizontal(|ui| {
                label(ui, "Link");
                let mut u = a.url.clone().unwrap_or_default();
                if ui
                    .add(egui::TextEdit::singleline(&mut u).desired_width(140.0))
                    .on_hover_text("URL link")
                    .changed()
                {
                    let v = (!u.is_empty()).then_some(u);
                    change = Some(Box::new(move |x| x.url = v.clone()));
                }
            });
            ui.horizontal(|ui| {
                label(ui, "Target");
                let mut t = a.target.clone().unwrap_or_default();
                let before = t.clone();
                // Any name can be typed; only with a link (legacy 5.5).
                let on = a.url.as_ref().is_some_and(|u| !u.is_empty());
                if let Some(v) = typed_box(ui, "text link target", &t, on, "Target") {
                    t = v;
                }
                ui.add_enabled_ui(on, |ui| {
                    egui::ComboBox::from_id_salt("text link target")
                        .selected_text("")
                        .width(18.0)
                        .show_ui(ui, |ui| {
                            for v in ["", "_blank", "_parent", "_self", "_top"] {
                                ui.selectable_value(&mut t, v.to_owned(), v);
                            }
                        })
                        .response
                        .on_hover_text("Target");
                });
                if t != before {
                    let v = (!t.is_empty()).then_some(t);
                    change = Some(Box::new(move |x| x.target = v.clone()));
                }
            });
        }
        if f.kind != Kind::Static {
            let as2 = crate::extlib::as_version(&s.doc) <= 2;
            ui.horizontal(|ui| {
                label(ui, "Variable");
                let mut v = if as2 {
                    f.variable.clone().unwrap_or_default()
                } else {
                    String::new()
                };
                if ui
                    .add_enabled(as2, egui::TextEdit::singleline(&mut v).desired_width(140.0))
                    .on_hover_text("Variable")
                    .changed()
                {
                    f.variable = (!v.is_empty()).then_some(v);
                }
            });
        }
        if f.kind == Kind::Input {
            ui.horizontal(|ui| {
                label(ui, "Max chars");
                let mut v = f.max_chars.unwrap_or(0);
                if ui
                    .add(egui::DragValue::new(&mut v).range(0..=65535))
                    .on_hover_text("Maximum characters allowed")
                    .changed()
                {
                    f.max_chars = (v > 0).then_some(v);
                }
            });
        }
    }
    if f != field {
        s.text_field(&f);
    }
    if let Some(c) = change {
        s.text_attrs(&*c);
    }
    act
}

/// Text ▸ Size's sizes (points), as legacy 5.5 lists them (checked 2026-12-06).
pub const TEXT_MENU_SIZES: [f64; 13] = [
    8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 18.0, 24.0, 36.0, 48.0, 72.0, 96.0, 120.0,
];

/// The family a font list shows as current: a device font by its own name, else the
/// face's family.
fn shown_family(face_name: &str, face: Option<&ide_render::fonts::FaceInfo>) -> String {
    if face_name.starts_with('_') {
        return face_name.to_owned();
    }
    face.map_or_else(|| face_name.to_owned(), |f| f.family.clone())
}

/// The box of an legacy 5.5 editable menu: `shown` until typed over. Returns what was typed, on
/// Enter or leaving it; Escape puts back what it had.
fn typed_box(
    ui: &mut egui::Ui,
    key: &'static str,
    shown: &str,
    enabled: bool,
    tip: &str,
) -> Option<String> {
    let id = ui.make_persistent_id(("typed box", key));
    let mut t = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| shown.to_owned());
    let r = ui
        .add_enabled(
            enabled,
            egui::TextEdit::singleline(&mut t)
                .id(id)
                .desired_width(120.0),
        )
        .on_hover_text(tip);
    if r.gained_focus() {
        // All of it selected, so that typing replaces it.
        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) {
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(t.chars().count()),
            );
            st.cursor.set_char_range(Some(all));
            st.store(ui.ctx(), id);
        }
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, t));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    (r.lost_focus() && t != shown && !ui.input(|i| i.key_pressed(egui::Key::Escape))).then_some(t)
}

/// The font a typed name gives: the first in the menu with the longest beginning of the name
/// (legacy 5.5 completes as it is typed, so "Geor" is Georgia, and a name no font has gives the
/// last one it came to). `None`: not even its first letter.
fn typed_family(
    db: &ide_render::fonts::FontDb,
    special: &[Vec<(String, String)>],
    typed: &str,
) -> Option<String> {
    let names: Vec<String> = crate::prefs::DEVICE_FONTS
        .iter()
        .flat_map(|g| g.iter().map(|f| (*f).to_owned()))
        .chain(special.iter().flatten().map(|(label, _)| label.clone()))
        .chain(db.families())
        .collect();
    let typed: Vec<char> = typed.trim().to_lowercase().chars().collect();
    let found = (1..=typed.len()).rev().find_map(|k| {
        let start: String = typed[..k].iter().collect();
        names.iter().find(|n| n.to_lowercase().starts_with(&start))
    })?;
    // A special font's label stands for its face.
    Some(
        special
            .iter()
            .flatten()
            .find(|(label, _)| label == found)
            .map_or_else(|| found.clone(), |(_, face)| face.clone()),
    )
}

/// A family's first style, as the font menu picks; anything else is a face already.
fn first_face(db: &ide_render::fonts::FontDb, family: &str) -> String {
    db.styles(family)
        .first()
        .map_or_else(|| family.to_owned(), |f| f.postscript.clone())
}

/// The font list's first sections: device fonts ([`crate::prefs::DEVICE_FONTS`]), the document's
/// missing fonts, then its font symbols as "Font 1*" (legacy 5.5's Font menu, 2026-11-10). Each is
/// (label, face).
fn special_fonts(s: &Session) -> Vec<Vec<(String, String)>> {
    let mut out: Vec<Vec<(String, String)>> = crate::prefs::DEVICE_FONTS
        .iter()
        .map(|g| {
            g.iter()
                .map(|f| ((*f).to_owned(), (*f).to_owned()))
                .collect()
        })
        .collect();
    // The document's missing fonts, as "(Vintage) System Default Font": the font and what it is
    // drawn with (legacy 5.5).
    if let Some(db) = s.renderer.fonts() {
        let missing: Vec<(String, String)> = crate::font_mapping::missing(&s.doc, db)
            .into_iter()
            .map(|m| {
                let to = ide_render::fonts::font_mapping(&m)
                    .map_or_else(|| crate::font_mapping::SYSTEM_DEFAULT.to_owned(), |t| t.0);
                (format!("({m}) {to}"), m)
            })
            .collect();
        if !missing.is_empty() {
            out.push(missing);
        }
    }
    let mut symbols: Vec<(String, String)> = ide_command::fonts::list(&s.doc)
        .iter()
        .filter_map(|f| {
            let name = f.name.as_deref()?;
            let leaf = name.rsplit('/').next().unwrap_or(name);
            Some((format!("{leaf}*"), f.font.clone()?))
        })
        .collect();
    symbols.sort_by(|a, b| ide_command::symbol::natural_cmp(&a.0, &b.0));
    if !symbols.is_empty() {
        out.push(symbols);
    }
    out
}

/// The preview's em size in pixels for each of Preferences ▸ Text's sizes (Small … Huge).
const PREVIEW_PX: [f32; 5] = [10.0, 14.0, 20.0, 26.0, 34.0];

/// Whether the list `key`, being drawn now, wasn't drawn in the pass before: a font menu
/// scrolls to the current font as it opens only, so that it can be scrolled away from it.
fn just_opened(ctx: &egui::Context, key: &str) -> bool {
    let id = egui::Id::new(("list drawn in pass", key));
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data_mut(|d| {
        let last = d.get_temp::<u64>(id);
        d.insert_temp(id, pass);
        last
    });
    last != Some(pass) && last != Some(pass.wrapping_sub(1))
}

/// A font menu (Properties ▸ Family, Text ▸ Font): the special sections, each followed by a
/// separator, then every family. With Preferences ▸ Text ▸ Show font preview each row shows
/// a sample drawn in its font, at the size chosen there; Show font names in English off
/// shows families in their own language. Returns the face picked (a family's first style);
/// `scroll` scrolls to the current one.
fn font_list(
    ui: &mut egui::Ui,
    db: &ide_render::fonts::FontDb,
    groups: &[Vec<(String, String)>],
    family: &str,
    scroll: bool,
) -> Option<String> {
    let tp = crate::prefs::text();
    let px = tp
        .font_preview
        .then(|| PREVIEW_PX[usize::from(tp.preview_size.min(4))]);
    // The samples' column: right of the longest special label (a missing font's
    // "(Font) System Default Font").
    let font = egui::TextStyle::Button.resolve(ui.style());
    let name_w = groups
        .iter()
        .flatten()
        .map(|(l, _)| {
            ui.fonts_mut(|f| f.layout_no_wrap(l.clone(), font.clone(), egui::Color32::WHITE))
                .size()
                .x
        })
        .fold(238.0f32, |a, w| a.max(w + 42.0));
    let mut picked = None;
    for g in groups {
        for (label, face) in g {
            let on = face.starts_with('_') && face == family;
            let shown = crate::prefs::menu_name(label, tp.english_names);
            // A missing font's sample is drawn with what it is drawn with; the Japanese
            // device fonts' in Japanese.
            let f = db
                .find(face, false, false)
                .or_else(|| db.substitute(face, false, false));
            let sample = crate::prefs::DEVICE_FONTS[1]
                .contains(&face.as_str())
                .then_some(ide_render::fonts::SAMPLES[1]);
            if font_row(ui, shown, f, sample, on, px, name_w).clicked() {
                picked = Some(face.clone());
            }
        }
        ui.separator();
    }
    // Every family, in sections by script with a separator between them, as legacy 5.5's (Latin,
    // Japanese, Traditional and Simplified Chinese, Korean, Arabic, Hebrew).
    let mut sections: Vec<Vec<(String, Vec<&ide_render::fonts::FaceInfo>)>> =
        vec![Vec::new(); ide_render::fonts::SAMPLES.len()];
    for fam in db.families() {
        let styles = db.styles(&fam);
        let g = styles.first().map_or(0, |f| font_script(ui.ctx(), f));
        sections[g].push((fam, styles));
    }
    let mut first = true;
    for sec in sections.iter().filter(|s| !s.is_empty()) {
        if !first {
            ui.separator();
        }
        first = false;
        for (fam, styles) in sec {
            let shown = db.menu_family(fam, tp.english_names);
            let r = font_row(
                ui,
                &shown,
                styles.first().copied(),
                None,
                *fam == family,
                px,
                name_w,
            );
            if *fam == family && scroll {
                r.scroll_to_me(Some(egui::Align::Center));
            }
            if r.clicked()
                && let Some(first) = styles.first()
            {
                picked = Some(first.postscript.clone());
            }
        }
    }
    picked
}

/// One font menu row: `label`, and with `px` the font's sample (`sample`, else its own)
/// at that em size, `name_w` from the row's left.
fn font_row(
    ui: &mut egui::Ui,
    label: &str,
    face: Option<&ide_render::fonts::FaceInfo>,
    sample: Option<&'static str>,
    selected: bool,
    px: Option<f32>,
    name_w: f32,
) -> egui::Response {
    let h = px
        .map_or(0.0, |px| px * 1.3 + 4.0)
        .max(ui.spacing().interact_size.y);
    let w = ui
        .available_width()
        .max(name_w + px.map_or(0.0, |px| px * 6.0));
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let v = ui.visuals();
    let (bg, fg) = if selected {
        (v.selection.bg_fill, v.selection.stroke.color)
    } else if r.hovered() {
        (
            v.widgets.hovered.weak_bg_fill,
            v.widgets.hovered.text_color(),
        )
    } else {
        (egui::Color32::TRANSPARENT, v.text_color())
    };
    let p = ui.painter();
    p.rect_filled(rect, 2.0, bg);
    // The font's kind, as legacy 5.5's icons: "Tt" or "O".
    if let Some(f) = face {
        let c = egui::pos2(rect.left() + 12.0, rect.center().y);
        font_kind_icon(p, c, font_kind(ui.ctx(), f), selected);
    }
    p.text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::TextStyle::Button.resolve(ui.style()),
        fg,
    );
    if let Some(tex) = px.and_then(|px| face.and_then(|f| sample_texture(ui.ctx(), f, sample, px)))
    {
        let size = tex.size_vec2();
        let at = egui::pos2(rect.left() + name_w, rect.center().y - size.y / 2.0);
        p.image(
            tex.id(),
            egui::Rect::from_min_size(at, size),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            fg,
        );
    }
    r
}

/// A face's [`ide_render::fonts::font_kind`], worked out once and kept.
fn font_kind(
    ctx: &egui::Context,
    face: &ide_render::fonts::FaceInfo,
) -> ide_render::fonts::FontKind {
    let id = egui::Id::new(("font kind", &face.postscript, face.index));
    if let Some(k) = ctx.data(|d| d.get_temp::<bool>(id)) {
        return if k {
            ide_render::fonts::FontKind::OpenType
        } else {
            ide_render::fonts::FontKind::TrueType
        };
    }
    let k = ide_render::fonts::font_kind(face);
    ctx.data_mut(|d| d.insert_temp(id, k == ide_render::fonts::FontKind::OpenType));
    k
}

/// A face's [`ide_render::fonts::script_group`], worked out once and kept.
fn font_script(ctx: &egui::Context, face: &ide_render::fonts::FaceInfo) -> usize {
    let id = egui::Id::new(("font script", &face.postscript, face.index));
    if let Some(g) = ctx.data(|d| d.get_temp::<usize>(id)) {
        return g;
    }
    let g = ide_render::fonts::script_group(face);
    ctx.data_mut(|d| d.insert_temp(id, g));
    g
}

/// A font menu's kind icon centred on `c`: legacy 5.5's blue "Tt" (a large T with a small one in
/// front) or slanted black "O".
fn font_kind_icon(
    p: &egui::Painter,
    c: egui::Pos2,
    kind: ide_render::fonts::FontKind,
    selected: bool,
) {
    let (blue, ink) = if selected {
        (egui::Color32::WHITE, egui::Color32::WHITE)
    } else {
        (
            egui::Color32::from_rgb(0x2a, 0x55, 0xa8),
            egui::Color32::from_gray(0x20),
        )
    };
    match kind {
        ide_render::fonts::FontKind::TrueType => {
            let st = egui::Stroke::new(1.6, blue);
            // The large T.
            p.line_segment([c + egui::vec2(-5.0, -5.0), c + egui::vec2(3.0, -5.0)], st);
            p.line_segment([c + egui::vec2(-1.0, -5.0), c + egui::vec2(-1.0, 5.0)], st);
            // The small one, lower right.
            let st = egui::Stroke::new(1.3, blue);
            p.line_segment([c + egui::vec2(1.0, 0.0), c + egui::vec2(6.0, 0.0)], st);
            p.line_segment([c + egui::vec2(3.5, 0.0), c + egui::vec2(3.5, 5.0)], st);
        }
        ide_render::fonts::FontKind::OpenType => {
            // A slanted oval.
            let pts: Vec<egui::Pos2> = (0..24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    let (x, y) = (2.8 * a.cos(), 5.0 * a.sin());
                    c + egui::vec2(x - 0.3 * y, y)
                })
                .collect();
            p.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.5, ink)));
        }
    }
}

/// A face's sample (`sample`, else its own) at `px`, drawn once and kept.
fn sample_texture(
    ctx: &egui::Context,
    face: &ide_render::fonts::FaceInfo,
    sample: Option<&'static str>,
    px: f32,
) -> Option<egui::TextureHandle> {
    let text = sample.unwrap_or_else(|| ide_render::fonts::sample_text(face));
    let id = egui::Id::new((
        "font sample",
        &face.postscript,
        face.index,
        px.to_bits(),
        text,
    ));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let tex = ide_render::fonts::sample_image(face, text, px).map(|(w, h, a)| {
        let rgba: Vec<u8> = a.iter().flat_map(|&v| [255, 255, 255, v]).collect();
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        ctx.load_texture(
            format!("font sample {}", face.postscript),
            img,
            Default::default(),
        )
    });
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// A change that sets the face (its own style, so no faux bold or italic).
fn set_face(face: String) -> AttrChange {
    Box::new(move |x| {
        x.face = Some(face.clone());
        x.bold = None;
        x.italic = None;
    })
}

/// A Text menu item that opens a dialog (the app shows it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDialog {
    CheckSpelling,
    SpellingSetup,
    FontEmbedding,
}

/// The Text menu, in legacy 5.5's order (Font, Size, Style, Align, Letter Spacing, Scrollable,
/// Check Spelling…, Spelling Setup…, Font Embedding…; TLF's Tab Ruler left out). Returns the dialog
/// an item asks for.
/// The Text menu's shortcuts (the stage's text keys; `App::keys` handles them, the test
/// `text_shortcuts_are_the_keys` checks it).
pub const TEXT_SHORTCUTS: &[(egui::KeyboardShortcut, TextOp)] = {
    use egui::{Key as K, KeyboardShortcut as S, Modifiers as M};
    const CS: M = M::COMMAND.plus(M::SHIFT);
    const CA: M = M::COMMAND.plus(M::ALT);
    &[
        (S::new(CS, K::P), TextOp::Plain),
        (S::new(CS, K::B), TextOp::Bold),
        (S::new(CS, K::I), TextOp::Italic),
        (S::new(CS, K::L), TextOp::Align("left")),
        (S::new(CS, K::C), TextOp::Align("center")),
        (S::new(CS, K::R), TextOp::Align("right")),
        (S::new(CS, K::J), TextOp::Align("justify")),
        (S::new(CA, K::ArrowRight), TextOp::SpacingUp),
        (S::new(CA, K::ArrowLeft), TextOp::SpacingDown),
        (S::new(CA, K::ArrowUp), TextOp::SpacingReset),
    ]
};

/// The Text menu (legacy 5.5's Font, Size, Style, Align and Letter Spacing submenus), on the
/// characters being edited, else the selected text fields, else the Text tool's settings.
/// The Font submenu scrolls (it lists every font family) and opens at the current one.
/// The text field the Text menu acts on: the one being edited, else the first selected.
fn menu_text_field(s: &Session) -> Option<ide_command::text::Field> {
    if let Some(t) = s.edited_text() {
        return Some(ide_command::text::Field::of(t));
    }
    s.selection
        .iter()
        .find_map(|er| match ide_command::element(&s.doc, &s.path(*er)) {
            Some(ide_model::PageElement::Text(t)) => Some(ide_command::text::Field::of(t)),
            _ => None,
        })
}

/// Whether a Text menu item (`Style ▸ Subscript`, a submenu's own name…) is enabled, as legacy 5.5
/// greys them: Letter Spacing only with a text field, Subscript and Superscript but for dynamic and
/// input text, Scrollable for those only; Faux Bold/Italic and TLF Tab Ruler always greyed (TLF
/// never planned).
pub fn text_menu_enabled(s: &Session, item: &str) -> bool {
    use ide_command::text::Kind;
    let field = menu_text_field(s);
    match item {
        "Style ▸ Faux Bold" | "Style ▸ Faux Italic" | "TLF Tab Ruler" => false,
        "Style ▸ Subscript" | "Style ▸ Superscript" => {
            field.is_none_or(|f| f.kind == Kind::Static)
        }
        "Scrollable" => s.text_scrollable_fields(),
        i if i == "Letter Spacing" || i.starts_with("Letter Spacing ▸ ") => field.is_some(),
        _ => true,
    }
}

pub fn text_menu(ui: &mut egui::Ui, s: &mut Session) -> Option<TextDialog> {
    let (field, a) = text_state(s);
    let mut dialog = None;
    let db = s.renderer.fonts().cloned();
    let face_name = a.face.clone().unwrap_or_else(|| "Times New Roman".into());
    let bold = a.bold == Some(true);
    let italic = a.italic == Some(true);
    let face = db
        .as_ref()
        .and_then(|db| db.find(&face_name, bold, italic).cloned());
    let family = shown_family(&face_name, face.as_ref());
    let mut change: Option<AttrChange> = None;
    let special = special_fonts(s);
    let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    ui.menu_button("Font", |ui| {
        let scroll = just_opened(ui.ctx(), "text-font-menu-open");
        let Some(db) = &db else {
            ui.weak("Fonts are still loading.");
            return;
        };
        egui::ScrollArea::vertical()
            .max_height(18.0 * row_h)
            .show(ui, |ui| {
                if let Some(f) = font_list(ui, db, &special, &family, scroll) {
                    change = Some(set_face(f));
                    ui.close();
                }
            });
    });
    ui.menu_button("Size", |ui| {
        let cur = a.size.unwrap_or(12.0);
        for v in TEXT_MENU_SIZES {
            if ui
                .add(egui::Button::new(format!("{v}")).selected((cur - v).abs() < 1e-9))
                .clicked()
            {
                change = Some(Box::new(move |x| x.size = Some(v)));
                ui.close();
            }
        }
    });
    let mut op: Option<TextOp> = None;
    let (is_bold, is_italic) = face
        .as_ref()
        .map_or((bold, italic), |f| (f.bold || bold, f.italic || italic));
    // Each item's shortcut, in the platform's style.
    let key = |o: TextOp| {
        TEXT_SHORTCUTS
            .iter()
            .find(|(_, t)| *t == o)
            .map(|(k, _)| *k)
    };
    let item = |ui: &mut egui::Ui, label: &str, on: bool, keys: Option<egui::KeyboardShortcut>| {
        let mut b = egui::Button::new(label).selected(on);
        if let Some(k) = keys {
            b = b.shortcut_text(ui.ctx().format_shortcut(&k));
        }
        ui.add(b).clicked()
    };
    // Legacy 5.5's Style menu (menu 152): no Plain (its key still works); Faux Bold and Faux Italic
    // are for TLF text only, greyed.
    ui.menu_button("Style", |ui| {
        let pos = a.character_position.clone().unwrap_or_default();
        for (label, on, keys, o) in [
            ("Bold", is_bold, key(TextOp::Bold), TextOp::Bold),
            ("Italic", is_italic, key(TextOp::Italic), TextOp::Italic),
        ] {
            if item(ui, label, on, keys) {
                op = Some(o);
                ui.close();
            }
        }
        ui.separator();
        ui.add_enabled(false, egui::Button::new("Faux Bold"));
        ui.add_enabled(false, egui::Button::new("Faux Italic"));
        ui.separator();
        let sub_on = text_menu_enabled(s, "Style ▸ Subscript");
        for (label, v, o) in [
            ("Subscript", "subscript", TextOp::Subscript),
            ("Superscript", "superscript", TextOp::Superscript),
        ] {
            if ui
                .add_enabled_ui(sub_on, |ui| item(ui, label, pos == v, None))
                .inner
            {
                op = Some(o);
                ui.close();
            }
        }
    });
    ui.separator();
    ui.menu_button("Align", |ui| {
        let cur = a.alignment.clone().unwrap_or_else(|| "left".into());
        for (label, v, keys) in [
            ("Align Left", "left", key(TextOp::Align("left"))),
            ("Align Center", "center", key(TextOp::Align("center"))),
            ("Align Right", "right", key(TextOp::Align("right"))),
            ("Justify", "justify", key(TextOp::Align("justify"))),
        ] {
            if item(ui, label, cur == v, keys) {
                op = Some(TextOp::Align(v));
                ui.close();
            }
        }
    });
    let spacing_on = text_menu_enabled(s, "Letter Spacing");
    ui.add_enabled_ui(spacing_on, |ui| {
        ui.menu_button("Letter Spacing", |ui| {
            for (label, keys, o) in [
                ("Increase", key(TextOp::SpacingUp), TextOp::SpacingUp),
                ("Decrease", key(TextOp::SpacingDown), TextOp::SpacingDown),
                ("Reset", key(TextOp::SpacingReset), TextOp::SpacingReset),
            ] {
                // Legacy 5.5's separator before Reset (menu 154).
                if o == TextOp::SpacingReset {
                    ui.separator();
                }
                if item(ui, label, false, keys) {
                    op = Some(o);
                    ui.close();
                }
            }
        })
    });
    ui.separator();
    // Scrollable: dynamic and input text only.
    let can_scroll = s.text_scrollable_fields();
    if ui
        .add_enabled(
            can_scroll,
            egui::Button::new("Scrollable").selected(can_scroll && field.scrollable),
        )
        .clicked()
    {
        s.text_scrollable(!field.scrollable);
        ui.close();
    }
    ui.separator();
    for (label, d) in [
        ("Check Spelling…", TextDialog::CheckSpelling),
        ("Spelling Setup…", TextDialog::SpellingSetup),
    ] {
        if ui.button(label).clicked() {
            dialog = Some(d);
            ui.close();
        }
    }
    ui.separator();
    if ui.button("Font Embedding…").clicked() {
        dialog = Some(TextDialog::FontEmbedding);
        ui.close();
    }
    // TLF text is never implemented: its Tab Ruler stays greyed, as Faux Bold/Italic.
    ui.add_enabled(false, egui::Button::new("TLF Tab Ruler"));
    if let Some(c) = change {
        s.text_attrs(&*c);
    }
    if let Some(o) = op {
        text_op(s, o);
    }
    dialog
}

/// A Text menu command that has a keyboard shortcut (or several share one rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOp {
    Plain,
    Bold,
    Italic,
    Subscript,
    Superscript,
    /// Align Left, Center, Right, Justify: `left`, `center`, `right`, `justify`.
    Align(&'static str),
    /// Letter Spacing ▸ Increase / Decrease (by 0.5) / Reset.
    SpacingUp,
    SpacingDown,
    SpacingReset,
}

/// Runs a Text menu command on the characters being edited, else the selected text fields, else the
/// Text tool's settings. Bold and italic (toggles) pick the family's face with that style; a family
/// without one is left as it is, since the face carries the style (as legacy 5.5 saves it).
pub fn text_op(s: &mut Session, op: TextOp) {
    let (_, a) = text_state(s);
    let db = s.renderer.fonts().cloned();
    let face_name = a.face.clone().unwrap_or_else(|| "Times New Roman".into());
    let (bold, italic) = (a.bold == Some(true), a.italic == Some(true));
    let face = db
        .as_ref()
        .and_then(|db| db.find(&face_name, bold, italic).cloned());
    let family = face
        .as_ref()
        .map_or(face_name.clone(), |f| f.family.clone());
    let (is_bold, is_italic) = face
        .as_ref()
        .map_or((bold, italic), |f| (f.bold || bold, f.italic || italic));
    let set_style = |b: bool, i: bool| -> AttrChange {
        let ps = db.as_ref().and_then(|db| {
            db.styles(&family)
                .into_iter()
                .find(|f| f.bold == b && f.italic == i)
                .map(|f| f.postscript.clone())
        });
        Box::new(move |x| match &ps {
            Some(ps) => {
                x.face = Some(ps.clone());
                x.bold = None;
                x.italic = None;
            }
            // No such face: nothing turned on, what the text has faked can go off.
            None => {
                x.bold = x.bold.filter(|_| b);
                x.italic = x.italic.filter(|_| i);
            }
        })
    };
    let pos = a.character_position.clone().unwrap_or_default();
    let spacing = a.letter_spacing.unwrap_or(0.0);
    let set_spacing =
        |v: f64| -> AttrChange { Box::new(move |x| x.letter_spacing = (v != 0.0).then_some(v)) };
    let change: AttrChange = match op {
        TextOp::Plain => set_style(false, false),
        TextOp::Bold => set_style(!is_bold, is_italic),
        TextOp::Italic => set_style(is_bold, !is_italic),
        TextOp::Subscript | TextOp::Superscript => {
            let v = if op == TextOp::Subscript {
                "subscript"
            } else {
                "superscript"
            };
            let on = pos != v;
            Box::new(move |x| x.character_position = on.then(|| v.to_owned()))
        }
        TextOp::Align(v) => Box::new(move |x| x.alignment = Some(v.to_owned())),
        TextOp::SpacingUp => set_spacing((spacing + 0.5).min(60.0)),
        TextOp::SpacingDown => set_spacing((spacing - 0.5).max(-60.0)),
        TextOp::SpacingReset => set_spacing(0.0),
    };
    s.text_attrs(&*change);
}

/// A shape armature's instance selected (legacy 5.5's IK Shape, `piIKShapeHdr`): X and Y where the
/// instance is (the outline's centre), which move the armature; W and H the outline's size at the
/// current frame, read only.
fn ik_shape(ui: &mut egui::Ui, s: &mut Session, er: ide_render::ElementRef) {
    kind_header(ui, crate::icons::Icon::KindShape, |ui| {
        ui.add_space(4.0);
        ui.label("IK Shape");
    });
    let path = s.path(er);
    let offset = s
        .timeline()
        .and_then(|t| t.layers.as_ref()?.iter().nth(er.layer))
        .and_then(|l| l.frames.as_ref()?.iter().nth(er.keyframe))
        .map_or(0, |f| s.edit_at().saturating_sub(f.index.unwrap_or(0)));
    let Some([x0, y0, w, h]) = ide_command::ik_shape::shape_box(&s.doc, &path, offset) else {
        return;
    };
    let (mut x, mut y) = (x0, y0);
    let mut moved = None;
    ui.horizontal(|ui| {
        let units = s.doc.dom.ruler_units();
        ui.add_sized(
            [20.0, 16.0],
            egui::Label::new(egui::RichText::new("X").weak()),
        );
        let rx = ui
            .add(unit_field(units, &mut x))
            .on_hover_text("Selection X position");
        ui.add_sized(
            [20.0, 16.0],
            egui::Label::new(egui::RichText::new("Y").weak()),
        );
        let ry = ui
            .add(unit_field(units, &mut y))
            .on_hover_text("Selection Y position");
        if (rx.changed() || ry.changed()) && (x != x0 || y != y0) {
            moved = Some((x - x0, y - y0));
        }
    });
    ui.horizontal(|ui| {
        for (k, v) in [("W", w), ("H", h)] {
            ui.add_sized(
                [20.0, 16.0],
                egui::Label::new(egui::RichText::new(k).weak()),
            );
            ui.add_enabled(
                false,
                egui::Label::new(format!(
                    "{:.2}",
                    v / crate::new_document::UNIT_SCALE[s.doc.dom.ruler_units()].0
                )),
            );
        }
    });
    if let Some((dx, dy)) = moved {
        let tw = |v: f64| (v * 20.0).round() / 20.0;
        s.move_selection(tw(dx), tw(dy));
    }
}

/// The selected armature bone (legacy 5.5's IK Bone): its name, LOCATION (its head joint, length,
/// angle, speed, pin), JOINT: ROTATION, X and Y TRANSLATION, SPRING. Ticking Constrain gives legacy
/// 5.5's limits (±45°, ±50 px) and turns the axis on.
fn bone(ui: &mut egui::Ui, s: &mut Session) {
    let Some((layer, keyframe, tail)) = s.selected_bone.clone() else {
        return;
    };
    let frame = s.current().frame;
    let Some(f) = s
        .timeline()
        .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
        .and_then(|l| l.frames.as_ref()?.iter().nth(keyframe))
        .cloned()
    else {
        s.selected_bone = None;
        return;
    };
    let Some(old) = ide_command::ik::bone_settings(&f, &tail) else {
        s.selected_bone = None;
        return;
    };
    let joints = ide_command::ik::joints(&f, frame.saturating_sub(f.index.unwrap_or(0)));
    let (head, end) = joints
        .iter()
        .find(|j| j.node == tail)
        .and_then(|j| Some((joints.get(j.parent?)?.at, j.at)))
        .unwrap_or(((0.0, 0.0), (0.0, 0.0)));
    let mut b = old.clone();
    // The bone's name and the arrows to its siblings, child and parent.
    let nav = ide_command::ik::bone_nav(&f, &tail).unwrap_or_default();
    let mut go = None;
    kind_header(ui, crate::icons::Icon::Bone, |ui| {
        ui.horizontal(|ui| {
            ui.label("IK Bone");
            ui.add_space(12.0);
            use crate::icons::Icon;
            for (icon, to, tip) in [
                (Icon::ArrowLeft, &nav.previous, "Previous sibling"),
                (Icon::ArrowRight, &nav.next, "Next sibling"),
                (Icon::ArrowDown, &nav.child, "Child"),
                (Icon::ArrowUp, &nav.parent, "Parent"),
            ] {
                if crate::icons::small_button(ui, icon, false, to.is_some())
                    .on_hover_text(tip)
                    .clicked()
                {
                    go = to.clone();
                }
            }
        })
    });
    let id = ui.id().with(("bone-name", layer, keyframe, &tail));
    let mut name = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| b.name.clone());
    let r = ui
        .add(egui::TextEdit::singleline(&mut name).desired_width(200.0))
        .on_hover_text("Instance name");
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        if !name.trim().is_empty() && name.trim() != b.name {
            report(s.rename_bone(name.trim()));
        }
    } else if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, name));
    }
    if let Some(t) = go {
        s.selected_bone = Some((layer, keyframe, t));
        return;
    }
    if section(ui, "LOCATION") {
        row(
            ui,
            "Position",
            format!("X: {:.2}   Y: {:.2}", head.0, head.1),
        );
        let angle =
            ide_command::ik::bone_angle(&f, &tail, frame.saturating_sub(f.index.unwrap_or(0)));
        row(
            ui,
            "Length",
            format!(
                "{:.1} px   Angle: {:.2}°",
                (end.0 - head.0).hypot(end.1 - head.1),
                angle
            ),
        );
        let mut speed = b.speed * 100.0;
        ui.horizontal(|ui| {
            ui.label("Speed:");
            ui.add(
                egui::DragValue::new(&mut speed)
                    .range(0.0..=100.0)
                    .suffix("%"),
            )
            .on_hover_text("Speed");
            ui.checkbox(&mut b.pin, "Pin")
                .on_hover_text("Pin the tail of the selected bone(s) to the stage");
        });
        b.speed = (speed / 100.0).clamp(0.0, 1.0);
    }
    let axis = |ui: &mut egui::Ui,
                title: &str,
                a: &mut ide_command::ik::Axis,
                limit: f64,
                unit: &str,
                tips: [&str; 4]| {
        if !section(ui, title) {
            return;
        }
        ui.checkbox(&mut a.enabled, "Enable").on_hover_text(tips[0]);
        let was = a.constrained;
        ui.checkbox(&mut a.constrained, "Constrain")
            .on_hover_text(tips[1]);
        if a.constrained && !was {
            a.enabled = true;
            if a.min == 0.0 && a.max == 0.0 {
                (a.min, a.max) = (-limit, limit);
            }
        }
        ui.add_enabled_ui(a.constrained, |ui| {
            ui.horizontal(|ui| {
                ui.label("Min:");
                ui.add(egui::DragValue::new(&mut a.min).suffix(unit))
                    .on_hover_text(tips[2]);
                ui.label("Max:");
                ui.add(egui::DragValue::new(&mut a.max).suffix(unit))
                    .on_hover_text(tips[3]);
            });
        });
    };
    axis(
        ui,
        "JOINT: ROTATION",
        &mut b.rotation,
        45.0,
        "°",
        [
            "Enable rotation around joint",
            "Constrain rotation around joint",
            "Minimum constraint",
            "Max constraint",
        ],
    );
    axis(
        ui,
        "JOINT: X TRANSLATION",
        &mut b.x,
        50.0,
        "",
        [
            "Enable movement along x-axis",
            "Constrain movement along x-axis",
            "Minimum setting for this constraint",
            "Maximum setting for this constraint",
        ],
    );
    axis(
        ui,
        "JOINT: Y TRANSLATION",
        &mut b.y,
        50.0,
        "",
        [
            "Enable movement along y-axis",
            "Constrain movement along y-axis",
            "Minimum setting for this constraint",
            "Maximum setting for this constraint",
        ],
    );
    if section(ui, "SPRING") {
        ui.horizontal(|ui| {
            ui.label("Strength:");
            ui.add(egui::DragValue::new(&mut b.strength).range(0.0..=100.0))
                .on_hover_text("spring value of the current bone");
            ui.label("Damping:");
            ui.add(egui::DragValue::new(&mut b.damping).range(0.0..=100.0))
                .on_hover_text("changes the rate of decay of the spring strength");
        });
    }
    if b != old
        && let Err(e) = s.set_bone_settings(&b)
    {
        log::warn!("bone: {e}");
    }
}

/// Legacy 5.5's ease types for armature poses, and how they are saved.
const ARMATURE_EASES: [(&str, Option<&str>); 9] = [
    ("none", None),
    ("Simple (Slow)", Some("simple quadratic")),
    ("Simple (Medium)", Some("simple cubic")),
    ("Simple (Fast)", Some("simple quartic")),
    ("Simple (Fastest)", Some("simple quintic")),
    ("Stop and Start (Slow)", Some("dual quadratic")),
    ("Stop and Start (Medium)", Some("dual cubic")),
    ("Stop and Start (Fast)", Some("dual quartic")),
    ("Stop and Start (Fastest)", Some("dual quintic")),
];

/// An armature's span selected in the Timeline (legacy 5.5's IK Armature): its name, EASE (of the
/// pose there), OPTIONS Type and Style, SPRINGS.
fn armature(ui: &mut egui::Ui, s: &mut Session, li: usize) {
    let frame = s.frame_sel.map_or(s.current().frame, |x| x.frames.0);
    let Some(f) = s
        .timeline()
        .and_then(|t| t.layers.as_ref()?.iter().nth(li))
        .and_then(|l| {
            l.frames.as_ref()?.iter().find(|f| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration()
            })
        })
        .cloned()
    else {
        return;
    };
    let pose = ide_command::ik::pose_at(&f, frame - f.index.unwrap_or(0));
    let Some(old) = ide_command::ik::armature_settings(&f, pose) else {
        return;
    };
    let mut a = old.clone();
    kind_header(ui, crate::icons::Icon::Bone, |ui| {
        ui.add_space(4.0);
        ui.label("IK Armature");
    });
    // The armature's name, applied when the field is left; a name legacy 5.5 refuses brings its
    // alert and the old name back.
    let id = ui.id().with(("armature-name", li, f.index));
    let mut name = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| a.name.clone());
    let r = ui
        .add(egui::TextEdit::singleline(&mut name).desired_width(200.0))
        .on_hover_text("Armature name");
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        if name != a.name {
            if ide_command::ik::valid_armature_name(&name) {
                a.name = name;
            } else {
                s.notice = Some(ide_command::ik::armature_name_alert(&name));
            }
        }
    } else if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, name));
    }
    if section(ui, "EASE") {
        ui.horizontal(|ui| {
            ui.label("Strength:");
            ui.add(egui::DragValue::new(&mut a.ease).range(-100.0..=100.0));
        });
        let shown = ARMATURE_EASES
            .iter()
            .find(|(_, t)| *t == a.ease_type.as_deref())
            .map_or(a.ease_type.clone().unwrap_or_default(), |(n, _)| {
                (*n).to_owned()
            });
        ui.horizontal(|ui| {
            ui.label("Type:");
            egui::ComboBox::from_id_salt("armature ease")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (name, saved) in ARMATURE_EASES {
                        if ui
                            .selectable_label(a.ease_type.as_deref() == saved, name)
                            .clicked()
                        {
                            a.ease_type = saved.map(str::to_owned);
                        }
                    }
                })
                .response
                .on_hover_text("Ease Type");
        });
    }
    if section(ui, "OPTIONS") {
        ui.horizontal(|ui| {
            ui.label("Type:");
            egui::ComboBox::from_id_salt("armature type")
                .selected_text(if a.runtime { "Runtime" } else { "Authortime" })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut a.runtime, false, "Authortime");
                    ui.selectable_value(&mut a.runtime, true, "Runtime");
                })
                .response
                .on_hover_text("Animation Type");
        });
        ui.horizontal(|ui| {
            ui.label("Style:");
            let name = |st: &str| match st {
                "wire" => "Wire",
                "line" => "Line",
                "none" => "None",
                _ => "Solid",
            };
            egui::ComboBox::from_id_salt("armature style")
                .selected_text(name(&a.style))
                .show_ui(ui, |ui| {
                    for st in ["wire", "solid", "line", "none"] {
                        ui.selectable_value(&mut a.style, st.to_owned(), name(st));
                    }
                })
                .response
                .on_hover_text("Armature Style");
        });
    }
    if section(ui, "SPRINGS") {
        ui.checkbox(&mut a.springs, "Enable")
            .on_hover_text("Enable springs for Armature");
    }
    if a != old
        && let Err(e) = s.set_armature_settings(li, frame, &a)
    {
        log::warn!("armature: {e}");
    }
}

/// The PolyStar's Tool Settings dialog, as its options file (legacy 5.5's PolyStar.xml) makes it.
fn polystar_id() -> egui::Id {
    egui::Id::new("polystar tool settings")
}

/// The last star point size (kept while the style is polygon).
fn polystar_point_id() -> egui::Id {
    egui::Id::new("polystar point size")
}

fn open_polystar_dialog(ctx: &egui::Context, s: &Session) {
    use crate::tool_settings::Field;
    let point = s
        .polystar_star
        .unwrap_or_else(|| ctx.data_mut(|d| *d.get_persisted_mut_or(polystar_point_id(), 0.5)));
    crate::tool_settings::open(
        ctx,
        polystar_id(),
        vec![
            (
                "Style:".into(),
                Field::Choice(
                    vec!["polygon".into(), "star".into()],
                    usize::from(s.polystar_star.is_some()),
                ),
            ),
            (
                "Number of Sides:".into(),
                Field::number(f64::from(s.polystar_sides), 3.0, 32.0, true),
            ),
            (
                "Star point size:".into(),
                Field::number(point, 0.0, 1.0, false),
            ),
        ],
    );
}

fn polystar_dialog(ctx: &egui::Context, s: &mut Session) {
    use crate::tool_settings::Value;
    let Some(v) = crate::tool_settings::show(ctx, polystar_id()) else {
        return;
    };
    if let [
        Value::Choice(style),
        Value::Number(sides),
        Value::Number(point),
    ] = v.as_slice()
    {
        s.polystar_sides = *sides as _;
        ctx.data_mut(|d| d.insert_persisted(polystar_point_id(), *point));
        s.polystar_star = (*style == 1).then_some(*point);
    }
}

/// The Properties sections folded, by title: kept in the settings folder across sessions, as legacy
/// 5.5 keeps them.
mod folded {
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    static FOLDED: Mutex<Option<BTreeSet<String>>> = Mutex::new(None);

    fn file() -> Option<std::path::PathBuf> {
        crate::spelling::config_dir().map(|d| d.join("properties-sections.json"))
    }

    fn with<R>(f: impl FnOnce(&mut BTreeSet<String>) -> R) -> R {
        let mut g = FOLDED.lock().unwrap_or_else(|e| e.into_inner());
        let set = g.get_or_insert_with(|| {
            file()
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        });
        f(set)
    }

    pub fn is(title: &str) -> bool {
        with(|s| s.contains(title))
    }

    pub fn set(title: &str, folded: bool) {
        let json = with(|s| {
            if folded {
                s.insert(title.to_owned());
            } else {
                s.remove(title);
            }
            serde_json::to_vec_pretty(&*s).ok()
        });
        if let (Some(p), Some(j)) = (file(), json) {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = crate::write_file(p, j);
        }
    }
}

/// A Properties section's heading, as legacy 5.5 draws them: a band across the panel with a
/// disclosure triangle and the title in capitals. A click folds or unfolds the section; each title
/// keeps its state, whatever is selected, across sessions ([`folded`]). Returns whether the section
/// is open (its contents drawn).
pub fn section(ui: &mut egui::Ui, title: &str) -> bool {
    let mut open = !folded::is(title);
    ui.add_space(2.0);
    let h = 18.0;
    let (rect, r) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
    if r.clicked() {
        open = !open;
        folded::set(title, !open);
    }
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let band = crate::theme::gray(if r.hovered() { 205 } else { 214 });
        p.rect_filled(rect, 0.0, band);
        let line = crate::theme::gray(190);
        p.hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, line));
        p.hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, line));
        let ink = ui.visuals().text_color();
        // The triangle: pointing down when open, right when folded.
        let c = egui::pos2(rect.left() + 9.0, rect.center().y);
        let pts = if open {
            vec![
                c + egui::vec2(-4.0, -2.5),
                c + egui::vec2(4.0, -2.5),
                c + egui::vec2(0.0, 3.0),
            ]
        } else {
            vec![
                c + egui::vec2(-2.5, -4.0),
                c + egui::vec2(3.0, 0.0),
                c + egui::vec2(-2.5, 4.0),
            ]
        };
        p.add(egui::Shape::convex_polygon(pts, ink, egui::Stroke::NONE));
        p.text(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(11.0),
            ink,
        );
    }
    open
}

/// A row's label, right-aligned in the label column.
fn row_label(ui: &mut egui::Ui, text: &str) {
    ui.add_sized(
        [60.0, 18.0],
        egui::Label::new(egui::RichText::new(text).weak()),
    );
}

/// A scrubby document value: typed values apply on Enter or leaving the field, a drag
/// when it ends (one History step either way). The new value when it changed.
fn doc_value(
    ui: &mut egui::Ui,
    key: &str,
    cur: f64,
    range: std::ops::RangeInclusive<f64>,
    show: impl Fn(f64) -> String,
    tip: &str,
) -> Option<f64> {
    let id = egui::Id::new(("properties document", key));
    let mut v = ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(cur);
    let r = ui
        .add(
            egui::DragValue::new(&mut v)
                .range(range)
                .speed(0.1)
                .max_decimals(2)
                .custom_formatter(move |v, _| show(v))
                .update_while_editing(false),
        )
        .on_hover_text(tip);
    if r.dragged() {
        ui.data_mut(|d| d.insert_temp(id, v));
        return None;
    }
    ui.data_mut(|d| d.remove::<f64>(id));
    ((r.changed() || r.drag_stopped()) && (v - cur).abs() > 1e-9).then_some(v)
}

/// The Document's properties with nothing selected (legacy 5.5's panel): PUBLISH (profile, Publish
/// Settings…, Player, Script, Class), PROPERTIES (FPS, Size, Stage, edited in place: each change
/// one "Modify FLA Document" step) and SWF HISTORY (Log, Clear, the newest three publishes).
fn document(ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
    use ide_command::publish_settings as ps;
    use ide_command::swf_history as hist;
    let mut act = None;
    kind_header(ui, crate::icons::Icon::Document, |ui| {
        ui.label("Document");
        ui.label(s.name.as_str());
    });

    if section(ui, "PUBLISH") {
        let stem = s.stem().to_owned();
        let mut x = s
            .doc
            .publish_settings
            .clone()
            .unwrap_or_else(|| ps::new_document(&stem));
        let before = x.to_bytes();
        ui.horizontal(|ui| {
            row_label(ui, "Profile:");
            ui.label(
                ps::profiles(&x)
                    .get(ps::current(&x))
                    .cloned()
                    .unwrap_or_default(),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(64.0);
            if ui
                .button("Publish Settings…")
                .on_hover_text("Edit publish settings")
                .clicked()
            {
                act = Some(Act::PublishSettings);
            }
        });
        ui.add_space(2.0);
        if crate::publish_settings::player_and_script(ui, &mut x, "properties") {
            act = Some(Act::ScriptSettings);
        }
        let as3 = ps::script(&x) == 3;
        ui.horizontal(|ui| {
            row_label(ui, "Class:");
            let id = egui::Id::new("properties document class");
            let saved = ps::get_or(&x, ps::SWF, "DocumentClass", "");
            let mut text = ui
                .data(|d| d.get_temp::<String>(id))
                .unwrap_or_else(|| saved.clone());
            let r = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(150.0))
                .on_hover_text("Document Class");
            if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, text.clone()));
            } else {
                ui.data_mut(|d| d.remove::<String>(id));
                if r.lost_focus() && text.trim() != saved {
                    act = Some(Act::SetDocumentClass(text.trim().to_owned()));
                }
            }
            // AS2 documents: the field stays, the pencil is greyed (legacy 5.5).
            if crate::icons::small_button(ui, crate::icons::Icon::Pencil, false, as3)
                .on_hover_text("Edit class definition")
                .clicked()
            {
                act = Some(Act::EditDocumentClass);
            }
        });
        if x.to_bytes() != before {
            s.set_publish_settings(x);
        }
    }

    if section(ui, "PROPERTIES") {
        let dom = &s.doc.dom;
        let mut values = ide_command::DocumentSettings::of(dom);
        let mut changed = false;
        ui.horizontal(|ui| {
            row_label(ui, "FPS:");
            // "24.00", as legacy 5.5 shows it.
            if let Some(v) = doc_value(
                ui,
                "fps",
                values.frame_rate,
                0.01..=120.0,
                |v| format!("{v:.2}"),
                "Frame rate",
            ) {
                values.frame_rate = v;
                changed = true;
            }
        });
        let units = dom
            .ruler_units()
            .min(crate::new_document::UNIT_SCALE.len() - 1);
        let (scale, _) = crate::new_document::UNIT_SCALE[units];
        ui.horizontal(|ui| {
            row_label(ui, "Size:");
            let range = 1.0 / scale..=2880.0 / scale;
            // In the ruler units: "7.64" inches, "550" pixels (legacy 5.5).
            let show = move |v: f64| crate::new_document::in_units(v * scale, units);
            if let Some(v) = doc_value(
                ui,
                "width",
                values.width / scale,
                range.clone(),
                show,
                "Stage width",
            ) {
                values.width = (v * scale).clamp(1.0, 2880.0);
                changed = true;
            }
            ui.label("x");
            if let Some(v) = doc_value(
                ui,
                "height",
                values.height / scale,
                range,
                show,
                "Stage height",
            ) {
                values.height = (v * scale).clamp(1.0, 2880.0);
                changed = true;
            }
            ui.label(crate::new_document::UNIT_ABBR[units]);
            if crate::icons::small_button(ui, crate::icons::Icon::Wrench, false, true)
                .on_hover_text("Edit document properties")
                .clicked()
            {
                act = Some(Act::DocumentSettings);
            }
        });
        ui.horizontal(|ui| {
            row_label(ui, "Stage:");
            let c = ide_render::shape::color(Some(&values.background_color), None);
            let mut rgb = [c.r, c.g, c.b];
            if crate::swatch_popup::rgb_button(
                ui,
                &mut rgb,
                crate::swatch_popup::PLAIN,
                Some(&s.doc),
            )
            .on_hover_text("Background color")
            .changed()
            {
                values.background_color = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                changed = true;
            }
        });
        if changed {
            report(s.modify_document(values));
        }
    }

    if section(ui, "SWF HISTORY") {
        let list = hist::entries(&s.doc);
        ui.horizontal(|ui| {
            ui.add_space(30.0);
            if ui
                .add_enabled(list.len() > hist::SHOWN, egui::Button::new("Log"))
                .on_hover_text("Display log in output panel")
                .clicked()
            {
                act = Some(Act::SwfLog);
            }
            ui.add_space(40.0);
            if ui
                .add_enabled(!list.is_empty(), egui::Button::new("Clear"))
                .on_hover_text("Clear SWF History")
                .clicked()
            {
                s.clear_swf_history();
            }
        });
        egui::Grid::new("properties swf history")
            .num_columns(5)
            .spacing([10.0, 2.0])
            .show(ui, |ui| {
                for (i, e) in list.iter().take(hist::SHOWN).enumerate() {
                    if hist::grew(&list, i) {
                        ui.label(
                            egui::RichText::new("⚠").color(Color32::from_rgb(0xE8, 0xB0, 0x00)),
                        )
                        .on_hover_text("SWF size increased over 50%");
                    } else {
                        ui.label("");
                    }
                    let (date, time) = crate::local_when(e.time);
                    ui.label(hist::size_text(e.size));
                    ui.label(date);
                    ui.label(time);
                    // Published with Permit debugging.
                    ui.label(if e.debug { "DEBUG" } else { "" });
                    ui.end_row();
                }
            });
    }
    act
}

#[cfg(test)]
mod text_header_tests {
    use super::*;

    /// A font name typed as legacy 5.5 completes it: here with only the device fonts and special
    /// ones to choose from.
    #[test]
    fn typed_font_names() {
        let db = ide_render::fonts::FontDb::new();
        let special = vec![vec![("Georgia*".to_owned(), "Font 1".to_owned())]];
        let typed = |t: &str| typed_family(&db, &special, t);
        assert_eq!(typed("_Ser").as_deref(), Some("_serif"));
        assert_eq!(typed("geor").as_deref(), Some("Font 1"));
        assert_eq!(typed("Gnome Sans").as_deref(), Some("Font 1"));
        assert_eq!(typed("Xylo"), None);
        assert_eq!(typed(" "), None);
    }
}

#[cfg(test)]
mod values_tests {
    use super::*;

    /// The Values dialog's keys as legacy 5.5's: Enter ends the typing, a second one is OK; Tab
    /// goes to the next value, all of it selected; Escape cancels, even while typing.
    #[test]
    fn values_keys_as_legacy() {
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        let run = |keys: &[egui::Event]| {
            let ctx = egui::Context::default();
            let mut st = ValuesEdit::new("labels", "Array", "one,two", false);
            let mut frame = |ev: Vec<egui::Event>| {
                let mut answer = None;
                let input = egui::RawInput {
                    events: ev,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    answer = answer.or(values_window(ui.ctx(), egui::Id::new("v"), &mut st));
                });
                out.textures_delta.clear();
                answer
            };
            for _ in 0..3 {
                assert_eq!(frame(vec![]), None);
            }
            // Tab: +, − and the arrow down, then the first value.
            let mut answers = Vec::new();
            for e in keys {
                let mut a = frame(vec![e.clone()]);
                for _ in 0..3 {
                    if a.is_none() {
                        a = frame(vec![]);
                    }
                }
                answers.push(a);
                if a.is_some() {
                    break;
                }
            }
            (answers, st.value())
        };
        let text = |t: &str| egui::Event::Text(t.into());
        let to_first = vec![key(egui::Key::Tab); 4];
        let with = |more: &[egui::Event]| [&to_first[..], more].concat();
        let (a, v) = run(&with(&[
            key(egui::Key::Tab),
            text("abc"),
            key(egui::Key::Enter),
            key(egui::Key::Enter),
        ]));
        assert_eq!(a.last(), Some(&Some(true)));
        assert_eq!(a.len(), 8, "the first Enter leaves it open: {a:?}");
        assert_eq!(v, "one,abc");
        let (a, _) = run(&with(&[text("abc"), key(egui::Key::Escape)]));
        assert_eq!(a.last(), Some(&Some(false)));
    }
}
