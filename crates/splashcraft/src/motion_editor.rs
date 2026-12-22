//! The Motion Editor (Window ▸ Motion Editor, the bottom dock's tab), as legacy 5.5 lays it out:
//! columns Property, Value, Ease, Keyframe and Graph; groups Basic motion, Transformation, Color
//! Effect (one effect, chosen with + and −), Filters (one sub-group a filter, + and −) and Eases.
//! Each row: its value at the playhead (X and Y where the instance is), the ease checkbox and menu,
//! the keyframe navigator and its graph over the Viewable frames. Groups have Reset Values;
//! clicking a row draws its graph at the Expanded graph size. On a graph, a click moves the
//! playhead and a keyframe drags to another value or frame; right-click a keyframe for Remove
//! Keyframe, Roving and its handles, elsewhere for Reset Property, Reverse Keyframes, Copy Curve
//! and Paste Curve. The bottom bar: playback, the current frame and time, Graph size, Expanded
//! graph size and Viewable frames.

use crate::icons::{Icon, small_button};
use crate::session::Session;
use ide_command::FramePath;
use ide_command::motion_edit::{ColorKind, Handle};

/// What the editor asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum MotionAct {
    /// Key property `id` with `value` at the playhead (X and Y as offsets).
    Key(String, f64),
    /// Several at once (a linked pair).
    KeyMany(Vec<(String, f64)>),
    /// Remove property `id`'s keyframe at the playhead.
    Unkey(String),
    /// The keyframe button on these properties (by place; a row and the one linked to it):
    /// keyed with their values there.
    AddKey(Vec<usize>),
    /// Remove property `k`'s keyframe at this frame of the span.
    RemoveKey(usize, u32),
    /// Move the playhead to this frame (of the timeline).
    Goto(u32),
    /// Properties ▸ Ease: the first ease's strength, easing every property.
    Easing(f64),
    /// Ease these properties (by place) by the tween's `i`-th ease, or not at all.
    EaseProperties(Vec<usize>, Option<usize>),
    /// The ease checkbox of these properties (by place).
    EaseEnabled(Vec<usize>, bool),
    /// Reset Values / Reset Property: these properties keep their first keyframe.
    Reset(Vec<usize>),
    /// Add an ease of this type (its default strength).
    AddEase(String),
    /// Change the `i`-th ease.
    SetEase(usize, ide_tween::ease::TimeMap),
    /// Remove the `i`-th ease.
    RemoveEase(usize),
    /// Properties ▸ Orient to path.
    Orient(bool),
    /// The path keyframe at the playhead roving (not pinned in time) or pinned.
    Roving(bool),
    /// The path keyframe at this frame of the span roving or pinned.
    RovingAt(u32, bool),
    /// Drag property `k`'s keyframe from frame `from` to `to` (of the span), to `value`.
    MoveKey {
        k: usize,
        from: u32,
        to: u32,
        value: Option<f64>,
    },
    /// A keyframe's handles.
    Handle(usize, u32, Handle),
    /// Property `k`'s keyframe at frame `at`: its `right` (else left) handle dragged to `to`
    /// (time offset ms, value); `scale` ms and value a pixel.
    MoveHandle {
        k: usize,
        at: u32,
        right: bool,
        to: (f64, f64),
        scale: (f64, f64),
    },
    /// Reverse Keyframes on property `k`.
    Reverse(usize),
    /// Paste Curve onto property `k`.
    PasteCurve(usize, Vec<ide_xfl::xml::Element>),
    /// The Color Effect (`None`: removed).
    ColorKind(Option<ColorKind>),
    /// The Tint colour (`#RRGGBB`) keyed at the playhead.
    TintColor(String),
    /// Filter properties: (filter, JSFL name, value), keyed at the playhead.
    Filter(Vec<(usize, String, ide_command::filters::Value)>),
    /// Add a filter (its XFL element name) / remove the `i`-th.
    AddFilter(String),
    RemoveFilter(usize),
    /// The bottom bar's Play / Stop and loop toggle.
    PlayStop,
    Loop,
}

/// An ease as the menus name it: its number and type ("2-Bounce").
pub fn ease_label(i: usize, t: &ide_tween::ease::TimeMap) -> String {
    let name = ide_tween::ease::KINDS
        .iter()
        .find(|k| k.0 == t.kind)
        .map_or(t.kind.as_str(), |k| k.1);
    format!("{}-{name}", i + 1)
}

/// An Ease menu: No Ease or one of `maps`; the choice when it changes.
fn ease_menu(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    maps: &[ide_tween::ease::TimeMap],
    current: Option<usize>,
    enabled: bool,
) -> Option<Option<usize>> {
    let mut v = current;
    ui.add_enabled_ui(enabled, |ui| {
        egui::ComboBox::from_id_salt(salt)
            .width(110.0)
            .selected_text(match v.and_then(|i| maps.get(i).map(|t| (i, t))) {
                Some((i, t)) => ease_label(i, t),
                None => "No Ease".into(),
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut v, None, "No Ease");
                for (i, t) in maps.iter().enumerate() {
                    ui.selectable_value(&mut v, Some(i), ease_label(i, t));
                }
            });
    });
    (v != current).then_some(v)
}

/// The motion tween the editor shows: the selected instance's, else the current layer's
/// at the playhead.
pub fn span(s: &Session) -> Option<(FramePath, u32)> {
    let frame = s.current().frame;
    if let [er] = s.selection[..] {
        let p = s.path(er);
        if let Some(x) = ide_command::motion::span_of(&s.doc, &p, frame) {
            return Some(x);
        }
    }
    let layer = s.selected_layer?;
    ide_command::motion::span_at(&s.doc, &s.current().timeline, layer, frame)
}

/// How a property row edits its value.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Num,
    Color,
    /// A menu of (label, value).
    Menu(&'static [(&'static str, &'static str)]),
    Check,
}

const QUALITY: &[(&str, &str)] = &[("Low", "1"), ("Medium", "2"), ("High", "3")];
const BEVEL_TYPE: &[(&str, &str)] = &[("Inner", "inner"), ("Outer", "outer"), ("Full", "full")];

/// A row's name, unit and kind, from its property id (filters: the part after the prefix).
fn describe(id: &str) -> (String, &'static str, Kind) {
    let fixed = |l: &str, u: &'static str| (l.to_owned(), u, Kind::Num);
    match id {
        "Motion_X" => return fixed("X", "px"),
        "Motion_Y" => return fixed("Y", "px"),
        "Motion_Z" => return fixed("Z", "px"),
        "Rotation_X" => return fixed("Rotation X", "°"),
        "Rotation_Y" => return fixed("Rotation Y", "°"),
        "Rotation_Z" => return fixed("Rotation Z", "°"),
        "Skew_X" => return fixed("Skew X", "°"),
        "Skew_Y" => return fixed("Skew Y", "°"),
        "Scale_X" => return fixed("Scale X", "%"),
        "Scale_Y" => return fixed("Scale Y", "%"),
        "Alpha_Amount" => return fixed("Alpha amount", "%"),
        "Brightness_Amount" => return fixed("Brightness", "%"),
        "Tint_Amount" => return fixed("Tint amount", "%"),
        "Tint_Color" => return ("Tint color".into(), "", Kind::Color),
        _ => {}
    }
    if let Some(rest) = id.strip_prefix("AdvClr_") {
        let (c, what) = rest.split_once('_').unwrap_or((rest, ""));
        let name = match c {
            "R" => "Red",
            "G" => "Green",
            "B" => "Blue",
            _ => "Alpha",
        };
        return if what == "Pct" {
            fixed(name, "%")
        } else {
            fixed(&format!("{name} offset"), "")
        };
    }
    let suffix = id.split_once('_').map_or(id, |x| x.1);
    match suffix {
        "BlurX" => fixed("Blur X", "px"),
        "BlurY" => fixed("Blur Y", "px"),
        "Strength" => fixed("Strength", "%"),
        "Angle" => fixed("Angle", "°"),
        "Distance" => fixed("Distance", "px"),
        "Quality" => ("Quality".into(), "", Kind::Menu(QUALITY)),
        "Type" => ("Type".into(), "", Kind::Menu(BEVEL_TYPE)),
        "Knockout" => ("Knockout".into(), "", Kind::Check),
        "InnerShadow" => ("Inner shadow".into(), "", Kind::Check),
        "InnerGlow" => ("Inner glow".into(), "", Kind::Check),
        "HideObject" => ("Hide object".into(), "", Kind::Check),
        "Color" => ("Color".into(), "", Kind::Color),
        "ShadowColor" => ("Shadow color".into(), "", Kind::Color),
        "HilightColor" => ("Highlight color".into(), "", Kind::Color),
        "Gradient" => ("Gradient".into(), "", Kind::Color),
        "Brightness" => fixed("Brightness", ""),
        "Contrast" => fixed("Contrast", ""),
        "Saturation" => fixed("Saturation", ""),
        "Hue" => fixed("Hue", "°"),
        s => fixed(s, ""),
    }
}

/// A filter element's name in the Filters group.
fn filter_name(element: &str) -> &'static str {
    match element {
        "DropShadowFilter" => "Drop Shadow",
        "BlurFilter" => "Blur",
        "GlowFilter" => "Glow",
        "BevelFilter" => "Bevel",
        "GradientGlowFilter" => "Gradient Glow",
        "GradientBevelFilter" => "Gradient Bevel",
        _ => "Adjust Color",
    }
}

/// The Filters + menu: (XFL element, name).
const FILTERS: &[&str] = &[
    "DropShadowFilter",
    "BlurFilter",
    "GlowFilter",
    "BevelFilter",
    "GradientGlowFilter",
    "GradientBevelFilter",
    "AdjustColorFilter",
];

/// The + and − buttons of a group.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PlusMinus {
    Color,
    Filters,
}

#[derive(Debug, Clone)]
enum Row {
    /// A group (depth 0) or sub-group (1): its name, collapse key, properties, whether it has
    /// the ease checkbox and menu and Reset Values, and + / −.
    Head {
        depth: u8,
        name: String,
        key: String,
        ks: Vec<usize>,
        ease: bool,
        pm: Option<PlusMinus>,
    },
    Prop {
        k: usize,
        depth: u8,
        /// Its partner for the link toggle (Scale X/Y, a filter's Blur X/Y).
        link: Option<(usize, String)>,
    },
}

/// The rows, as legacy 5.5 groups them.
fn rows(m: &ide_tween::motion::Motion, color: Option<ColorKind>) -> Vec<Row> {
    let mut out = Vec::new();
    let find = |id: &str| {
        m.properties
            .iter()
            .position(|p| p.id == id && p.filter.is_none())
    };
    let group = |out: &mut Vec<Row>, name: &str, ids: &[&str]| {
        let ks: Vec<usize> = ids.iter().filter_map(|i| find(i)).collect();
        if ks.is_empty() {
            return;
        }
        out.push(Row::Head {
            depth: 0,
            name: name.into(),
            key: name.into(),
            ks: ks.clone(),
            ease: true,
            pm: None,
        });
        for &k in &ks {
            let link = match m.properties[k].id.as_str() {
                "Scale_X" => find("Scale_Y").map(|j| (j, "scale".to_owned())),
                "Scale_Y" => find("Scale_X").map(|j| (j, "scale".to_owned())),
                _ => None,
            };
            out.push(Row::Prop { k, depth: 1, link });
        }
    };
    group(
        &mut out,
        "Basic motion",
        &[
            "Motion_X",
            "Motion_Y",
            "Motion_Z",
            "Rotation_X",
            "Rotation_Y",
            "Rotation_Z",
        ],
    );
    group(
        &mut out,
        "Transformation",
        &["Skew_X", "Skew_Y", "Scale_X", "Scale_Y"],
    );
    // Color Effect: its one effect as a sub-group.
    out.push(Row::Head {
        depth: 0,
        name: "Color Effect".into(),
        key: "Color Effect".into(),
        ks: Vec::new(),
        ease: false,
        pm: Some(PlusMinus::Color),
    });
    if let Some(c) = color {
        let ks: Vec<usize> = m
            .properties
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                p.filter.is_none()
                    && match c {
                        ColorKind::Alpha => p.id == "Alpha_Amount",
                        ColorKind::Brightness => p.id == "Brightness_Amount",
                        ColorKind::Tint => p.id.starts_with("Tint_"),
                        ColorKind::Advanced => p.id.starts_with("AdvClr_"),
                    }
            })
            .map(|(k, _)| k)
            .collect();
        out.push(Row::Head {
            depth: 1,
            name: c.label().into(),
            key: c.label().into(),
            ks: ks.clone(),
            ease: true,
            pm: None,
        });
        out.extend(ks.into_iter().map(|k| Row::Prop {
            k,
            depth: 2,
            link: None,
        }));
    }
    // Filters: a sub-group each, numbered when there are several.
    out.push(Row::Head {
        depth: 0,
        name: "Filters".into(),
        key: "Filters".into(),
        ks: Vec::new(),
        ease: false,
        pm: Some(PlusMinus::Filters),
    });
    let count = m
        .properties
        .iter()
        .filter_map(|p| p.filter)
        .max()
        .map_or(0, |n| n + 1);
    for i in 0..count {
        let ks: Vec<usize> = m
            .properties
            .iter()
            .enumerate()
            .filter(|(_, p)| p.filter == Some(i))
            .map(|(k, _)| k)
            .collect();
        let Some(el) = ks
            .first()
            .and_then(|&k| ide_command::tween_filters::property_name(&m.properties[k].id))
            .map(|x| x.0)
        else {
            continue;
        };
        let name = if count > 1 {
            format!("{}-{}", i + 1, filter_name(el))
        } else {
            filter_name(el).into()
        };
        out.push(Row::Head {
            depth: 1,
            key: format!("filter {i}"),
            name,
            ks: ks.clone(),
            ease: true,
            pm: None,
        });
        for &k in &ks {
            let id = &m.properties[k].id;
            let partner = |s: &str| {
                ks.iter()
                    .copied()
                    .find(|&j| m.properties[j].id.ends_with(s))
                    .map(|j| (j, format!("blur {i}")))
            };
            let link = if id.ends_with("_BlurX") {
                partner("_BlurY")
            } else if id.ends_with("_BlurY") {
                partner("_BlurX")
            } else {
                None
            };
            out.push(Row::Prop { k, depth: 2, link });
        }
    }
    out
}

/// The editor's view settings and selections (kept for the session).
#[derive(Debug, Clone, PartialEq)]
struct View {
    graph: f32,
    expanded: f32,
    frames: u32,
    /// The first frame the graphs show.
    first: u32,
    /// The selected row's property (drawn at the Expanded graph size).
    selected: Option<usize>,
    /// The selected keyframe: (property, frame).
    key: Option<(usize, u32)>,
    collapsed: Vec<String>,
    /// Linked pairs (by key: "scale", "blur 0", …).
    links: Vec<(String, bool)>,
    tips: bool,
    fit: bool,
    /// The tween the selections belong to (document, timeline, span) and its properties (id,
    /// filter) as they were.
    of: Option<ShownOf>,
}

/// What [`View::of`] holds: a name, and names each with an optional index.
type ShownOf = (String, Vec<(String, Option<usize>)>);

impl Default for View {
    fn default() -> Self {
        Self {
            graph: 40.0,
            expanded: 200.0,
            frames: 15,
            first: 0,
            selected: None,
            key: None,
            collapsed: Vec::new(),
            links: Vec::new(),
            tips: true,
            fit: false,
            of: None,
        }
    }
}

impl View {
    /// What is selected, kept on its property when the tween's properties have changed (a
    /// colour effect or filter added or removed, here or by Undo), and dropped for another
    /// tween, or when it can't be told which property it was. Whether it's the same tween with
    /// the same properties.
    fn follow(&mut self, tween: String, m: &ide_tween::motion::Motion) -> bool {
        let now: Vec<(String, Option<usize>)> = m
            .properties
            .iter()
            .map(|p| (p.id.clone(), p.filter))
            .collect();
        let was = match self.of.replace((tween.clone(), now.clone())) {
            None => Some((tween.clone(), now.clone())),
            was => was,
        };
        let same = was.as_ref().is_some_and(|w| w.0 == tween && w.1 == now);
        if !same {
            let was = was.filter(|w| w.0 == tween).map(|w| w.1);
            let place = |k: usize| -> Option<usize> {
                let was = was.as_ref()?;
                let id = &was.get(k)?.0;
                // Something added after it.
                if now.len() >= was.len() && now.get(k) == was.get(k) {
                    return Some(k);
                }
                let one = |l: &[(String, Option<usize>)]| {
                    let mut it = (0..l.len()).filter(|&i| &l[i].0 == id);
                    it.next().filter(|_| it.next().is_none())
                };
                one(was).and_then(|_| one(&now))
            };
            self.selected = self.selected.and_then(place);
            self.key = self.key.and_then(|(k, at)| Some((place(k)?, at)));
        }
        // A keyframe that is gone isn't selected.
        self.key = self.key.filter(|&(k, at)| {
            m.properties
                .get(k)
                .is_some_and(|p| p.keyframes.iter().any(|q| q.time.round() as u32 == at))
        });
        same
    }

    fn linked(&self, key: &str) -> bool {
        self.links
            .iter()
            .find(|l| l.0 == key)
            .map_or(key.starts_with("blur"), |l| l.1)
    }
}

/// A keyframe's handle being dragged: the property, the key's frame, which side, the handle's
/// (frames, value) at the start, the scales (frames and units a pixel) and the pointer's start.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HandleDrag {
    k: usize,
    frame: u32,
    right: bool,
    from: (f64, f64),
    per_px: (f64, f64),
    start: egui::Pos2,
}

impl HandleDrag {
    /// The handle (frames, value) with the pointer at `p`.
    fn at(&self, p: egui::Pos2) -> (f64, f64) {
        (
            self.from.0 + f64::from(p.x - self.start.x) * self.per_px.0,
            self.from.1 - f64::from(p.y - self.start.y) * self.per_px.1,
        )
    }
}

/// A keyframe being dragged: (property, its frame, the value scale (units a pixel), the
/// pointer's start).
#[derive(Debug, Clone, Copy, PartialEq)]
struct KeyDrag {
    k: usize,
    frame: u32,
    per_px: f64,
    start: egui::Pos2,
    value: f64,
}

/// A nice step for about `n` labels over `span`.
fn nice_step(span: f64, n: f64) -> f64 {
    let raw = (span / n).max(1e-9);
    let p = 10f64.powf(raw.log10().floor());
    let m = raw / p;
    p * if m < 1.5 {
        1.0
    } else if m < 3.5 {
        2.0
    } else if m < 7.5 {
        5.0
    } else {
        10.0
    }
}

pub fn show(ui: &mut egui::Ui, s: &Session, looping: bool) -> Option<MotionAct> {
    let Some((fp, offset)) = span(s) else {
        ui.weak("Select a motion tween (its span on the Timeline, or its instance) to edit its properties.");
        return None;
    };
    let f = ide_command::frame_ref_pub(&s.doc, &fp)?;
    let m = ide_tween::xfl::motion_object(f)?;
    let color = ide_command::motion_edit::color_kind(&s.doc, &fp);
    let start = f.index.unwrap_or(0);
    let dur = f.duration().max(1);
    let t = f64::from(offset);
    // X and Y as where the instance is: its position at frame 0 plus the offsets.
    let base = ide_command::motion::matrix_at(&s.doc, &fp, 0).map_or((0.0, 0.0), |b| (b[4], b[5]));
    let view_id = egui::Id::new("motion-editor-view");
    let mut view: View = ui.ctx().data(|d| d.get_temp(view_id)).unwrap_or_default();
    let curve_id = egui::Id::new("motion-editor-curve");
    let curve: Option<Vec<ide_xfl::xml::Element>> = ui.ctx().data(|d| d.get_temp(curve_id));
    let drag_id = egui::Id::new("motion-editor-key-drag");
    let mut drag: Option<KeyDrag> = ui.ctx().data(|d| d.get_temp(drag_id));
    let hdrag_id = egui::Id::new("motion-editor-handle-drag");
    let mut hdrag: Option<HandleDrag> = ui.ctx().data(|d| d.get_temp(hdrag_id));
    if !view.follow(format!("{:?} {:?} {fp:?}", s.name, s.file), &m) {
        drag = None;
        hdrag = None;
    }
    let mut out = None;
    let mut copied = None;
    // The panel menu (legacy 5.5's MENU 247): Show Tooltips (on), Auto-Zoom Height to Fit View.
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            crate::icons::menu_button(ui, Icon::PanelMenu, "Panel menu", |ui| {
                if ui
                    .add(egui::Button::new("Show Tooltips").selected(view.tips))
                    .clicked()
                {
                    view.tips = !view.tips;
                    ui.close();
                }
                if ui
                    .add(egui::Button::new("Auto-Zoom Height to Fit View").selected(view.fit))
                    .clicked()
                {
                    view.fit = !view.fit;
                    ui.close();
                }
            });
        });
    });
    let all = rows(&m, color);
    let value_of = |k: usize, at: f64| -> f64 {
        let p = &m.properties[k];
        match p.id.as_str() {
            "Motion_X" => base.0 + m.offset(at).0,
            "Motion_Y" => base.1 + m.offset(at).1,
            _ => p.value(m.eased(p, at)).unwrap_or(0.0),
        }
    };
    let bottom_h = 26.0;
    let graph_w = (ui.available_width() - 470.0).max(120.0);
    let frames = view.frames.clamp(1, 1000);
    let fw = graph_w / frames as f32;
    view.first = view.first.min(dur.saturating_sub(frames));
    let first_frame = view.first;
    let fx = |rect: egui::Rect, frame: f64| {
        rect.left() + (frame - f64::from(first_frame)) as f32 * fw + fw / 2.0
    };
    let shown_rows = all
        .iter()
        .filter(|r| matches!(r, Row::Prop { k, .. } if describe(&m.properties[*k].id).2 == Kind::Num || describe(&m.properties[*k].id).2 == Kind::Color))
        .count()
        .max(1);
    let row_h = if view.fit {
        ((ui.available_height() - bottom_h - 60.0 - 22.0 * 6.0) / shown_rows as f32 - 4.0).max(24.0)
    } else {
        view.graph.max(20.0)
    };
    let scroll_h = (ui.available_height() - bottom_h).max(60.0);
    egui::ScrollArea::vertical()
        .max_height(scroll_h)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            egui::Grid::new("motion-editor")
                .num_columns(5)
                .striped(true)
                .spacing([6.0, 2.0])
                .show(ui, |ui| {
                    for h in ["Property", "Value", "Ease", "Keyframe"] {
                        ui.label(egui::RichText::new(h).weak());
                    }
                    // The frame ruler, the playhead's frame boxed.
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(graph_w, 16.0), egui::Sense::click_and_drag());
                    let painter = ui.painter_at(rect);
                    for k in 0..frames {
                        let fr = view.first + k;
                        if fr >= dur {
                            break;
                        }
                        let x = fx(rect, f64::from(fr));
                        let n = start + fr + 1;
                        if n == 1 || n.is_multiple_of(5) {
                            painter.text(
                                egui::pos2(x, rect.center().y),
                                egui::Align2::CENTER_CENTER,
                                n.to_string(),
                                egui::FontId::proportional(9.0),
                                crate::theme::gray(0x40),
                            );
                        } else {
                            painter.line_segment(
                                [egui::pos2(x, rect.bottom() - 3.0), egui::pos2(x, rect.bottom())],
                                egui::Stroke::new(1.0, crate::theme::gray(0x80)),
                            );
                        }
                    }
                    if (view.first..view.first + frames).contains(&offset) {
                        let x = fx(rect, t);
                        painter.rect_stroke(
                            egui::Rect::from_center_size(egui::pos2(x, rect.center().y), egui::vec2(fw.max(8.0), 14.0)),
                            1.0,
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(0xd0, 0x20, 0x20)),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if (resp.clicked() || resp.dragged())
                        && let Some(p) = resp.interact_pointer_pos()
                    {
                        let k = view.first + ((p.x - rect.left()) / fw).max(0.0) as u32;
                        let k = k.min(dur - 1);
                        if k != offset {
                            out = Some(MotionAct::Goto(start + k));
                        }
                    }
                    ui.end_row();
                    let mut hidden: Option<u8> = None;
                    for row in &all {
                        let depth = match row {
                            Row::Head { depth, .. } | Row::Prop { depth, .. } => *depth,
                        };
                        if let Some(h) = hidden {
                            if depth > h {
                                continue;
                            }
                            hidden = None;
                        }
                        match row {
                            Row::Head { depth, name, key, ks, ease, pm } => {
                                let open = !view.collapsed.contains(key);
                                ui.horizontal(|ui| {
                                    ui.add_space(f32::from(*depth) * 12.0);
                                    let arrow = if open { "▾" } else { "▸" };
                                    if ui
                                        .add(egui::Label::new(egui::RichText::new(format!("{arrow} {name}")).strong()).sense(egui::Sense::click()))
                                        .clicked()
                                    {
                                        if open {
                                            view.collapsed.push(key.clone());
                                        } else {
                                            view.collapsed.retain(|c| c != key);
                                        }
                                    }
                                });
                                if !open {
                                    hidden = Some(*depth);
                                }
                                ui.label("");
                                if *ease && !ks.is_empty() {
                                    ui.horizontal(|ui| {
                                        let mut v = ks.iter().any(|&k| !ignored(&s.doc, &fp, k));
                                        if ui
                                            .checkbox(&mut v, "")
                                            .on_hover_text("Enable or Disable Ease")
                                            .changed()
                                        {
                                            out = Some(MotionAct::EaseEnabled(ks.clone(), v));
                                        }
                                        let first = m.properties[ks[0]].time_map;
                                        let same = ks.iter().all(|&k| m.properties[k].time_map == first);
                                        if let Some(e) = ease_menu(ui, ("me-group", key), &m.time_maps, first.filter(|_| same), v) {
                                            out = Some(MotionAct::EaseProperties(ks.clone(), e));
                                        }
                                    });
                                } else {
                                    ui.label("");
                                }
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    match pm {
                                        Some(PlusMinus::Color) => {
                                            let minus = small_button(ui, Icon::Minus, false, color.is_some())
                                                .on_hover_text("Remove Color, Filter or Ease");
                                            egui::Popup::menu(&minus).show(|ui| {
                                                if let Some(c) = color
                                                    && ui.button(c.label()).clicked()
                                                {
                                                    out = Some(MotionAct::ColorKind(None));
                                                    ui.close();
                                                }
                                            });
                                            let plus = small_button(ui, Icon::Plus, false, true)
                                                .on_hover_text("Add Color, Filter or Ease");
                                            egui::Popup::menu(&plus).show(|ui| {
                                                for c in ColorKind::ALL {
                                                    if ui
                                                        .add(egui::Button::new(c.label()).selected(color == Some(c)))
                                                        .clicked()
                                                    {
                                                        if color != Some(c) {
                                                            out = Some(MotionAct::ColorKind(Some(c)));
                                                        }
                                                        ui.close();
                                                    }
                                                }
                                            });
                                        }
                                        Some(PlusMinus::Filters) => {
                                            let names: Vec<(usize, String)> = all
                                                .iter()
                                                .filter_map(|r| match r {
                                                    Row::Head { depth: 1, key, name, .. } => key
                                                        .strip_prefix("filter ")
                                                        .and_then(|i| i.parse().ok())
                                                        .map(|i| (i, name.clone())),
                                                    _ => None,
                                                })
                                                .collect();
                                            let minus = small_button(ui, Icon::Minus, false, !names.is_empty())
                                                .on_hover_text("Remove Color, Filter or Ease");
                                            egui::Popup::menu(&minus).show(|ui| {
                                                for (i, n) in &names {
                                                    if ui.button(n).clicked() {
                                                        out = Some(MotionAct::RemoveFilter(*i));
                                                        ui.close();
                                                    }
                                                }
                                            });
                                            let plus = small_button(ui, Icon::Plus, false, true)
                                                .on_hover_text("Add Color, Filter or Ease");
                                            egui::Popup::menu(&plus).show(|ui| {
                                                for el in FILTERS {
                                                    if ui.button(filter_name(el)).clicked() {
                                                        out = Some(MotionAct::AddFilter((*el).into()));
                                                        ui.close();
                                                    }
                                                }
                                            });
                                        }
                                        None if !ks.is_empty()
                                            && small_button(ui, Icon::ResetScale, false, true)
                                                .on_hover_text("Reset Values")
                                                .clicked()
                                            => {
                                                out = Some(MotionAct::Reset(ks.clone()));
                                            }
                                        None => {}
                                    }
                                });
                                ui.label("");
                                ui.end_row();
                            }
                            Row::Prop { k, depth, link } => {
                                let k = *k;
                                let p = &m.properties[k];
                                let (label, unit, kind) = describe(&p.id);
                                let selected = view.selected == Some(k);
                                // Property: click to select (its graph expanded).
                                let name_resp = ui
                                    .horizontal(|ui| {
                                        ui.add_space(f32::from(*depth) * 12.0);
                                        ui.add(
                                            egui::Label::new(if selected {
                                                egui::RichText::new(&label).strong()
                                            } else {
                                                egui::RichText::new(&label)
                                            })
                                            .sense(egui::Sense::click()),
                                        )
                                    })
                                    .inner;
                                if name_resp.clicked() {
                                    view.selected = if selected { None } else { Some(k) };
                                }
                                let filter = p.filter;
                                let jsfl = ide_command::tween_filters::property_name(&p.id).map(|x| x.1);
                                // Value.
                                ui.horizontal(|ui| match kind {
                                    Kind::Num => {
                                        let v = value_of(k, t);
                                        let id = crate::kept::owner(s).with(("motion value", s.selected_layer, start, offset, k));
                                        let typed = crate::kept::number(ui, id, v, "", |d| {
                                            d.speed(0.5)
                                                .max_decimals(1)
                                                .suffix(if unit.is_empty() { String::new() } else { format!(" {unit}") })
                                        });
                                        if let Some(nv) = typed.filter(|nv| (nv - v).abs() > 1e-9) {
                                            let linked = link.as_ref().filter(|l| view.linked(&l.1));
                                            out = Some(match (filter, jsfl) {
                                                (Some(i), Some(name)) => {
                                                    let mut l = vec![(i, name.to_owned(), ide_command::filters::Value::Num(nv))];
                                                    if let Some((j, _)) = linked
                                                        && let Some(n2) = ide_command::tween_filters::property_name(&m.properties[*j].id)
                                                    {
                                                        l.push((i, n2.1.to_owned(), ide_command::filters::Value::Num(nv)));
                                                    }
                                                    MotionAct::Filter(l)
                                                }
                                                _ => {
                                                    let key = match p.id.as_str() {
                                                        "Motion_X" => nv - base.0,
                                                        "Motion_Y" => nv - base.1,
                                                        _ => nv,
                                                    };
                                                    match linked {
                                                        Some((j, _)) => {
                                                            let other = value_of(*j, t);
                                                            let ratio = if v.abs() > 1e-9 { nv / v } else { 1.0 };
                                                            MotionAct::KeyMany(vec![
                                                                (p.id.clone(), key),
                                                                (m.properties[*j].id.clone(), other * ratio),
                                                            ])
                                                        }
                                                        None => MotionAct::Key(p.id.clone(), key),
                                                    }
                                                }
                                            });
                                        }
                                        if let Some((_, key)) = link {
                                            let on = view.linked(key);
                                            if small_button(ui, if on { Icon::ConstrainOn } else { Icon::ConstrainOff }, false, true)
                                                .on_hover_text("Link X and Y property values")
                                                .clicked()
                                            {
                                                view.links.retain(|l| &l.0 != key);
                                                view.links.push((key.clone(), !on));
                                            }
                                        }
                                    }
                                    Kind::Color => {
                                        let c = p.color(m.eased(p, t)).unwrap_or(0xff);
                                        let shown = [(c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8];
                                        if p.id.ends_with("Gradient") {
                                            ui.weak("—");
                                        } else if let mut rgb = shown
                                            && crate::swatch_popup::rgb_button(ui, &mut rgb, crate::swatch_popup::PLAIN, None).changed()
                                        {
                                            let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                                            out = Some(match (filter, jsfl) {
                                                (Some(i), Some(name)) => MotionAct::Filter(vec![(i, name.to_owned(), ide_command::filters::Value::Str(hex))]),
                                                _ => MotionAct::TintColor(hex),
                                            });
                                        }
                                    }
                                    Kind::Menu(items) => {
                                        let now = plain_value(&s.doc, &fp, k).unwrap_or_default();
                                        // Quality 1-3 (legacy 5.5 shows 0 as Low); a bevel's type
                                        // 0-2.
                                        let idx = if items == QUALITY {
                                            match now.as_str() {
                                                "3" => 2,
                                                "2" => 1,
                                                _ => 0,
                                            }
                                        } else {
                                            match now.as_str() {
                                                "1" => 1,
                                                "2" => 2,
                                                _ => 0,
                                            }
                                        };
                                        let cur = items[idx].0;
                                        egui::ComboBox::from_id_salt(("me-menu", k))
                                            .width(70.0)
                                            .selected_text(cur)
                                            .show_ui(ui, |ui| {
                                                for (l, v) in items.iter() {
                                                    if ui.selectable_label(*l == cur, *l).clicked()
                                                        && *l != cur
                                                        && let (Some(i), Some(name)) = (filter, jsfl)
                                                    {
                                                        let val = if items == QUALITY {
                                                            ide_command::filters::Value::Num(v.parse().unwrap_or(1.0))
                                                        } else {
                                                            ide_command::filters::Value::Str((*v).into())
                                                        };
                                                        out = Some(MotionAct::Filter(vec![(i, name.to_owned(), val)]));
                                                    }
                                                }
                                            });
                                    }
                                    Kind::Check => {
                                        let mut on = plain_value(&s.doc, &fp, k).as_deref() == Some("1");
                                        if ui.checkbox(&mut on, "").changed()
                                            && let (Some(i), Some(name)) = (filter, jsfl)
                                        {
                                            out = Some(MotionAct::Filter(vec![(i, name.to_owned(), ide_command::filters::Value::Bool(on))]));
                                        }
                                    }
                                });
                                let graphed = matches!(kind, Kind::Num | Kind::Color);
                                if !graphed {
                                    // No ease, keyframes or graph for a plain value.
                                    ui.label("");
                                    ui.label("");
                                    ui.label("");
                                    ui.end_row();
                                    continue;
                                }
                                // Ease.
                                ui.horizontal(|ui| {
                                    let mut on = !ignored(&s.doc, &fp, k);
                                    if ui
                                        .checkbox(&mut on, "")
                                        .on_hover_text("Enable or Disable Ease")
                                        .changed()
                                    {
                                        out = Some(MotionAct::EaseEnabled(vec![k], on));
                                    }
                                    if let Some(e) = ease_menu(ui, ("me-ease", k), &m.time_maps, p.time_map, on) {
                                        out = Some(MotionAct::EaseProperties(vec![k], e));
                                    }
                                });
                                // Keyframe: previous, add or remove here, next.
                                let at: Vec<u32> = p.keyframes.iter().map(|q| q.time.round() as u32).collect();
                                let here = at.contains(&offset);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let prev = at.iter().rev().find(|&&q| q < offset).copied();
                                    let next = at.iter().find(|&&q| q > offset).copied();
                                    if small_button(ui, Icon::KeyPrev, false, prev.is_some())
                                        .on_hover_text("Previous keyframe")
                                        .clicked()
                                    {
                                        out = prev.map(|q| MotionAct::Goto(start + q));
                                    }
                                    let (icon, tip) = if here {
                                        (Icon::KeyRemove, "Remove the keyframe here")
                                    } else {
                                        (Icon::KeyAdd, "Add a keyframe here")
                                    };
                                    if small_button(ui, icon, false, !(here && offset == 0)).on_hover_text(tip).clicked() {
                                        out = Some(match (here, filter) {
                                            (true, None) => MotionAct::Unkey(p.id.clone()),
                                            (true, Some(_)) => MotionAct::RemoveKey(k, offset),
                                            // A linked pair together.
                                            (false, _) => MotionAct::AddKey(
                                                std::iter::once(k)
                                                    .chain(link.as_ref().filter(|l| view.linked(&l.1)).map(|l| l.0))
                                                    .collect(),
                                            ),
                                        });
                                    }
                                    if small_button(ui, Icon::KeyNext, false, next.is_some())
                                        .on_hover_text("Next keyframe")
                                        .clicked()
                                    {
                                        out = next.map(|q| MotionAct::Goto(start + q));
                                    }
                                });
                                // The graph.
                                let h = if selected { view.expanded.max(row_h) } else { row_h };
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(graph_w, h), egui::Sense::click_and_drag());
                                let painter = ui.painter_at(rect);
                                painter.rect_filled(rect, 0.0, if selected { crate::theme::gray(225) } else { crate::theme::gray(240) });
                                for kf in 0..frames {
                                    let x = rect.left() + kf as f32 * fw;
                                    painter.line_segment(
                                        [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                                        egui::Stroke::new(1.0, crate::theme::gray(215)),
                                    );
                                }
                                let values: Vec<f64> = (0..dur)
                                    .map(|q| if kind == Kind::Color { 0.0 } else { value_of(k, f64::from(q)) })
                                    .collect();
                                let (mut lo, mut hi) = values
                                    .iter()
                                    .fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
                                if hi - lo < 1e-9 {
                                    lo -= 1.0;
                                    hi += 1.0;
                                }
                                let pad = 4.0;
                                let per_px = (hi - lo) / f64::from((rect.height() - 2.0 * pad).max(1.0));
                                let at_y = |v: f64| rect.bottom() - pad - ((v - lo) / per_px) as f32;
                                // Value labels: the lowest, or a scale on an expanded graph.
                                let label_color = crate::theme::gray(0x30);
                                if selected {
                                    let step = nice_step(hi - lo, (h / 40.0).max(2.0) as f64);
                                    let mut v = (lo / step).ceil() * step;
                                    while v <= hi + 1e-9 {
                                        let y = at_y(v);
                                        painter.line_segment(
                                            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                                            egui::Stroke::new(1.0, crate::theme::gray(205)),
                                        );
                                        painter.text(egui::pos2(rect.left() + 3.0, y), egui::Align2::LEFT_BOTTOM, ide_command::motion::num((v * 100.0).round() / 100.0), egui::FontId::proportional(9.0), label_color);
                                        v += step;
                                    }
                                } else if kind == Kind::Num {
                                    painter.text(egui::pos2(rect.left() + fw / 2.0 + 6.0, rect.bottom() - 1.0), egui::Align2::LEFT_BOTTOM, ide_command::motion::num((values.first().copied().unwrap_or(0.0) * 10.0).round() / 10.0), egui::FontId::proportional(9.0), label_color);
                                }
                                // The curve: solid where it changes, dotted where it doesn't.
                                let last_key = at.last().copied().unwrap_or(0);
                                let line = egui::Stroke::new(1.2, crate::theme::gray(0));
                                for q in view.first..(view.first + frames).min(dur.saturating_sub(1)) {
                                    let (a, b) = (values[q as usize], values[q as usize + 1]);
                                    let pa = egui::pos2(fx(rect, f64::from(q)), at_y(a));
                                    let pb = egui::pos2(fx(rect, f64::from(q + 1)), at_y(b));
                                    if q >= last_key || (a - b).abs() < 1e-9 {
                                        painter.extend(egui::Shape::dashed_line(&[pa, pb], line, 2.0, 2.0));
                                    } else {
                                        painter.line_segment([pa, pb], line);
                                    }
                                }
                                // A dragged keyframe drawn where it would go.
                                let moved = drag.filter(|d| d.k == k).and_then(|d| {
                                    let p = ui.input(|i| i.pointer.hover_pos())?;
                                    let df = ((p.x - d.start.x) / fw).round() as i64;
                                    let to = (i64::from(d.frame) + df).clamp(0, i64::from(dur) - 1) as u32;
                                    let v = d.value - f64::from(p.y - d.start.y) * d.per_px;
                                    Some((d.frame, to, v))
                                });
                                for &q in &at {
                                    if q < view.first || q >= view.first + frames {
                                        continue;
                                    }
                                    let (qq, v) = match moved {
                                        Some((from, to, v)) if from == q => (to, if kind == Kind::Color { 0.0 } else { v }),
                                        _ => (q, values.get(q as usize).copied().unwrap_or(0.0)),
                                    };
                                    let c = egui::pos2(fx(rect, f64::from(qq)), at_y(v));
                                    let sel = view.key == Some((k, q));
                                    painter.rect_filled(
                                        egui::Rect::from_center_size(c, egui::vec2(5.0, 5.0)),
                                        0.0,
                                        if sel { egui::Color32::from_rgb(0x20, 0xa0, 0x20) } else { crate::theme::gray(0) },
                                    );
                                }
                                // The selected keyframe's handles, and its neighbours' facing it,
                                // on a number graph (not the path's X and Y): a line to a dot
                                // (legacy 5.5).
                                let mut handles: Vec<(u32, bool, (f64, f64), egui::Pos2)> = Vec::new();
                                if kind == Kind::Num
                                    && p.id != "Motion_X"
                                    && p.id != "Motion_Y"
                                    && let Some(j) = view
                                        .key
                                        .filter(|x| x.0 == k)
                                        .and_then(|x| p.keyframes.iter().position(|f| f.time.round() as u32 == x.1))
                                {
                                    let green = egui::Color32::from_rgb(0x20, 0xa0, 0x40);
                                    let mut add = |i: usize, right: bool| {
                                        let Some(f) = p.keyframes.get(i) else { return };
                                        let h = if right { f.next } else { f.previous };
                                        if h.0 == 0.0 {
                                            return;
                                        }
                                        let mut h = (f.time + h.0, h.1);
                                        if let Some(d) = hdrag.filter(|d| d.k == k && d.frame == f.time.round() as u32 && d.right == right)
                                            && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
                                        {
                                            let (t, v) = d.at(pos);
                                            h = (f.time + t, v);
                                        }
                                        let key = egui::pos2(fx(rect, f.time), at_y(f.value));
                                        let dot = egui::pos2(fx(rect, h.0), at_y(h.1));
                                        painter.line_segment([key, dot], egui::Stroke::new(1.0, green));
                                        painter.circle_filled(dot, 2.5, green);
                                        handles.push((f.time.round() as u32, right, (h.0 - f.time, h.1), dot));
                                    };
                                    add(j, false);
                                    add(j, true);
                                    if j > 0 {
                                        add(j - 1, true);
                                    }
                                    add(j + 1, false);
                                }
                                if resp.drag_started()
                                    && let Some(o) = ui.input(|i| i.pointer.press_origin())
                                    && let Some(&(frame, right, from, _)) = handles.iter().find(|h| h.3.distance(o) <= 5.0)
                                {
                                    hdrag = Some(HandleDrag {
                                        k,
                                        frame,
                                        right,
                                        from,
                                        per_px: (f64::from(1.0 / fw), per_px),
                                        start: o,
                                    });
                                }
                                if let Some(d) = hdrag.filter(|d| d.k == k)
                                    && resp.drag_stopped()
                                    && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                                {
                                    hdrag = None;
                                    let (t, v) = d.at(pos);
                                    if pos != d.start {
                                        out = Some(MotionAct::MoveHandle {
                                            k,
                                            at: d.frame,
                                            right: d.right,
                                            to: (t * 1000.0, v),
                                            scale: (d.per_px.0 * 1000.0, d.per_px.1),
                                        });
                                    }
                                }
                                let handling = hdrag.is_some_and(|d| d.k == k);
                                if (view.first..view.first + frames).contains(&offset) {
                                    let px = fx(rect, t);
                                    painter.line_segment(
                                        [egui::pos2(px, rect.top()), egui::pos2(px, rect.bottom())],
                                        egui::Stroke::new(1.0, egui::Color32::from_rgb(0xd0, 0x20, 0x20)),
                                    );
                                }
                                // The keyframe under a point, if any.
                                let key_at = |pos: egui::Pos2| -> Option<u32> {
                                    at.iter().copied().find(|&q| {
                                        let v = values.get(q as usize).copied().unwrap_or(0.0);
                                        egui::pos2(fx(rect, f64::from(q)), at_y(v)).distance(pos) <= 5.0
                                    })
                                };
                                let frame_at = |x: f32| -> u32 {
                                    (view.first + ((x - rect.left()) / fw).max(0.0) as u32).min(dur - 1)
                                };
                                let resp = if view.tips
                                    && drag.is_none()
                                    && let Some(pos) = resp.hover_pos()
                                {
                                    let q = frame_at(pos.x);
                                    let v = values.get(q as usize).copied().unwrap_or(0.0);
                                    resp.on_hover_text(format!("{}: {} {unit}", start + q + 1, ide_command::motion::num((v * 10.0).round() / 10.0)))
                                } else {
                                    resp
                                };
                                if resp.drag_started()
                                    && !handling
                                    && let Some(o) = ui.input(|i| i.pointer.press_origin())
                                    && let Some(q) = key_at(o)
                                {
                                    view.key = Some((k, q));
                                    drag = Some(KeyDrag {
                                        k,
                                        frame: q,
                                        per_px: if kind == Kind::Color { 0.0 } else { per_px },
                                        start: o,
                                        value: values.get(q as usize).copied().unwrap_or(0.0),
                                    });
                                }
                                if resp.drag_stopped()
                                    && let Some((from, to, v)) = moved
                                {
                                    drag = None;
                                    let value = (kind == Kind::Num && (v - values[from as usize]).abs() > 1e-9).then_some(match p.id.as_str() {
                                        "Motion_X" => v - base.0,
                                        "Motion_Y" => v - base.1,
                                        _ => v,
                                    });
                                    if from != to || value.is_some() {
                                        view.key = Some((k, to));
                                        out = Some(MotionAct::MoveKey { k, from, to, value });
                                    }
                                } else if drag.is_none_or(|d| d.k != k)
                                    && !handling
                                    && (resp.clicked() || resp.dragged())
                                    && let Some(pos) = resp.interact_pointer_pos()
                                    && !handles.iter().any(|h| h.3.distance(pos) <= 5.0)
                                {
                                    // A click on a keyframe selects it; elsewhere moves the playhead.
                                    if resp.clicked() {
                                        view.key = key_at(pos).map(|q| (k, q));
                                    }
                                    let q = key_at(pos).unwrap_or_else(|| frame_at(pos.x));
                                    if q != offset {
                                        out = Some(MotionAct::Goto(start + q));
                                    }
                                }
                                if resp.secondary_clicked()
                                    && let Some(pos) = resp.interact_pointer_pos()
                                {
                                    view.key = key_at(pos).map(|q| (k, q));
                                }
                                let menu_key = view.key.filter(|x| x.0 == k).map(|x| x.1);
                                let pk = p.keyframes.clone();
                                resp.context_menu(|ui| match menu_key {
                                    Some(q) => {
                                        let j = pk.iter().position(|x| x.time.round() as u32 == q).unwrap_or(0);
                                        let kf = &pk[j];
                                        if ui.add_enabled(j > 0, egui::Button::new("Remove Keyframe")).clicked() {
                                            out = Some(MotionAct::RemoveKey(k, q));
                                            ui.close();
                                        }
                                        let path = p.id == "Motion_X" || p.id == "Motion_Y";
                                        if path {
                                            ui.separator();
                                            let middle = j > 0 && j + 1 < pk.len();
                                            if ui
                                                .add_enabled(middle, egui::Button::new("Roving").selected(kf.roving))
                                                .clicked()
                                            {
                                                out = Some(MotionAct::RovingAt(q, !kf.roving));
                                                ui.close();
                                            }
                                        }
                                        ui.separator();
                                        // A side with a handle offers Linear, one without Smooth;
                                        // Corner greyed with none, Smooth point with both (legacy
                                        // 5.5).
                                        let (left, right) = ide_command::motion_edit::sides(kf.previous, kf.next);
                                        let (lh, ll) = if left { (Handle::LinearLeft, "Linear left") } else { (Handle::SmoothLeft, "Smooth left") };
                                        let (rh, rl) = if right { (Handle::LinearRight, "Linear right") } else { (Handle::SmoothRight, "Smooth right") };
                                        for (label, h, on) in [
                                            ("Corner point", Handle::Corner, left || right),
                                            ("Smooth point", Handle::Smooth, !(left && right)),
                                            (ll, lh, j > 0),
                                            (rl, rh, j + 1 < pk.len()),
                                        ] {
                                            if ui.add_enabled(on && kind == Kind::Num, egui::Button::new(label)).clicked() {
                                                out = Some(MotionAct::Handle(k, q, h));
                                                ui.close();
                                            }
                                        }
                                    }
                                    None => {
                                        if ui.button("Reset Property").clicked() {
                                            out = Some(MotionAct::Reset(vec![k]));
                                            ui.close();
                                        }
                                        if ui.add_enabled(pk.len() > 1, egui::Button::new("Reverse Keyframes")).clicked() {
                                            out = Some(MotionAct::Reverse(k));
                                            ui.close();
                                        }
                                        ui.separator();
                                        if ui.button("Copy Curve").clicked() {
                                            copied = ide_command::motion_edit::copy_curve(&s.doc, &fp, k);
                                            ui.close();
                                        }
                                        if ui.add_enabled(curve.is_some(), egui::Button::new("Paste Curve")).clicked() {
                                            if let Some(c) = &curve {
                                                out = Some(MotionAct::PasteCurve(k, c.clone()));
                                            }
                                            ui.close();
                                        }
                                    }
                                });
                                ui.end_row();
                            }
                        }
                    }
                });
            eases(ui, crate::kept::owner(s).with((s.selected_layer, start)), &m, graph_w, &mut out);
        });
    // The bottom bar.
    ui.separator();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let last = start + dur - 1;
        let now = s.current().frame;
        if small_button(ui, Icon::Rewind, false, true)
            .on_hover_text("Go to first frame")
            .clicked()
        {
            out = Some(MotionAct::Goto(start));
        }
        if small_button(ui, Icon::StepBack, false, now > start)
            .on_hover_text("Step back one frame")
            .clicked()
        {
            out = Some(MotionAct::Goto(now - 1));
        }
        let (icon, tip) = if s.playing {
            (Icon::Pause, "Stop")
        } else {
            (Icon::Play, "Play")
        };
        if small_button(ui, icon, false, true)
            .on_hover_text(tip)
            .clicked()
        {
            out = Some(MotionAct::PlayStop);
        }
        if small_button(ui, Icon::StepForward, false, now < last)
            .on_hover_text("Step forward one frame")
            .clicked()
        {
            out = Some(MotionAct::Goto(now + 1));
        }
        if small_button(ui, Icon::GoToEnd, false, true)
            .on_hover_text("Go to last frame")
            .clicked()
        {
            out = Some(MotionAct::Goto(last));
        }
        ui.add_space(8.0);
        if ui
            .selectable_label(looping, "⟲")
            .on_hover_text("Loop")
            .clicked()
        {
            out = Some(MotionAct::Loop);
        }
        let mut fr = now + 1;
        if ui
            .add(egui::DragValue::new(&mut fr).range(1..=u32::MAX))
            .on_hover_text("Current frame")
            .changed()
        {
            out = Some(MotionAct::Goto(fr.saturating_sub(1)));
        }
        // Elapsed Time, typed or dragged (as the Timeline's: the nearest whole frame).
        let fps = s.doc.dom.frame_rate().max(0.01);
        let total = s.frame_count().max(1);
        let mut secs = f64::from(now) / fps;
        if ui
            .add(
                egui::DragValue::new(&mut secs)
                    .range(0.0..=f64::from(total - 1) / fps)
                    .speed(1.0 / fps)
                    .fixed_decimals(1)
                    .suffix(" s"),
            )
            .on_hover_text("Elapsed Time")
            .changed()
        {
            out = Some(MotionAct::Goto(
                ((secs * fps).round() as u32).min(total - 1),
            ));
        }
        // Center Frame: the playhead in the middle of the viewable frames.
        if small_button(ui, Icon::CenterFrame, false, true)
            .on_hover_text("Center Frame")
            .clicked()
        {
            let half = view.frames.max(1) / 2;
            view.first = offset
                .saturating_sub(half)
                .min(dur.saturating_sub(view.frames.max(1)));
        }
        ui.add_space(8.0);
        ui.add(
            egui::DragValue::new(&mut view.graph)
                .range(20.0..=400.0)
                .max_decimals(0),
        )
        .on_hover_text("Graph Size");
        ui.add(
            egui::DragValue::new(&mut view.expanded)
                .range(20.0..=800.0)
                .max_decimals(0),
        )
        .on_hover_text("Expanded Graph Size");
        ui.add(egui::DragValue::new(&mut view.frames).range(1..=dur.max(1)))
            .on_hover_text("Viewable Frames");
        // The graphs' horizontal scroll.
        if dur > view.frames {
            let mut first = view.first;
            if ui
                .add(egui::Slider::new(&mut first, 0..=dur - view.frames).show_value(false))
                .changed()
            {
                view.first = first;
            }
        }
    });
    // Keep the playhead in view while playing or stepping.
    if offset < view.first {
        view.first = offset;
    } else if offset >= view.first + view.frames.max(1) {
        view.first = offset + 1 - view.frames.max(1);
    }
    if !ui.input(|i| i.pointer.any_down()) && out.is_none() {
        drag = None;
        hdrag = None;
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(view_id, view);
        match drag {
            Some(x) => {
                d.insert_temp(drag_id, x);
            }
            None => d.remove::<KeyDrag>(drag_id),
        }
        match hdrag {
            Some(x) => {
                d.insert_temp(hdrag_id, x);
            }
            None => d.remove::<HandleDrag>(hdrag_id),
        }
        if let Some(c) = copied {
            d.insert_temp(curve_id, c);
        }
    });
    out
}

/// Property `k` has its ease turned off (`ignoreTimeMap="1"`).
fn ignored(doc: &ide_model::Document, fp: &FramePath, k: usize) -> bool {
    property_attr(doc, fp, k, "ignoreTimeMap").as_deref() == Some("1")
}

/// A plain property's `value` (quality, knockout, …).
fn plain_value(doc: &ide_model::Document, fp: &FramePath, k: usize) -> Option<String> {
    property_attr(doc, fp, k, "value")
}

fn property_attr(
    doc: &ide_model::Document,
    fp: &FramePath,
    k: usize,
    name: &str,
) -> Option<String> {
    let f = ide_command::frame_ref_pub(doc, fp)?;
    let xml = f.motion_object.as_ref()?;
    let mut i = 0;
    let mut out = None;
    xml.walk(&mut |e| {
        if e.name == "Property" {
            if i == k {
                out = e.attr(name).map(str::to_owned);
            }
            i += 1;
        }
    });
    out
}

/// The Eases group: each ease with its strength (or a Custom ease's curve), + to add one and −
/// to remove one.
fn eases(
    ui: &mut egui::Ui,
    owner: egui::Id,
    m: &ide_tween::motion::Motion,
    graph_w: f32,
    out: &mut Option<MotionAct>,
) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.strong("▾ Eases");
        ui.spacing_mut().item_spacing.x = 0.0;
        let minus = small_button(ui, Icon::Minus, false, m.time_maps.len() > 1)
            .on_hover_text("Remove Color, Filter or Ease");
        egui::Popup::menu(&minus).show(|ui| {
            for (i, tm) in m.time_maps.iter().enumerate().skip(1) {
                if ui.button(ease_label(i, tm)).clicked() {
                    *out = Some(MotionAct::RemoveEase(i));
                    ui.close();
                }
            }
        });
        let add =
            small_button(ui, Icon::Plus, false, true).on_hover_text("Add Color, Filter or Ease");
        egui::Popup::menu(&add).show(|ui| {
            for &(kind, name, _) in ide_tween::ease::KINDS {
                if ui.button(name).clicked() {
                    *out = Some(MotionAct::AddEase(kind.into()));
                    ui.close();
                }
            }
        });
    });
    let last = (m.duration - 1.0).max(1.0);
    egui::Grid::new("motion-editor-eases")
        .num_columns(3)
        .striped(true)
        .spacing([8.0, 2.0])
        .show(ui, |ui| {
            for (i, tm) in m.time_maps.iter().enumerate() {
                ui.label(format!("  {}", ease_label(i, tm)));
                if tm.kind == "Custom" {
                    ui.weak("drag points; double-click adds, Alt+click removes");
                    if let Some(n) = custom_editor(ui, i, tm, graph_w) {
                        *out = Some(MotionAct::SetEase(i, n));
                    }
                    ui.end_row();
                    continue;
                }
                let (lo, hi) = match tm.kind.as_str() {
                    "Quadratic" | "Cubic" | "Quartic" | "Quintic" | "DualQuadratic"
                    | "DualCubic" | "DualQuartic" | "DualQuintic" => (-100.0, 100.0),
                    _ => (0.0, 100.0),
                };
                let id = owner.with(("ease strength", i));
                if let Some(v) = crate::kept::number(ui, id, tm.strength, "", |d| {
                    d.range(lo..=hi).speed(0.5).max_decimals(0)
                }) {
                    let mut n = tm.clone();
                    n.strength = v.round();
                    *out = Some(MotionAct::SetEase(i, n));
                }
                // Its curve over the tween, dotted as legacy 5.5 draws it.
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(graph_w, 30.0), egui::Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, crate::theme::gray(245));
                let pts: Vec<egui::Pos2> = (0..=last as u32)
                    .map(|k| {
                        let u = f64::from(k) / last;
                        let e = tm.map(u, last);
                        egui::pos2(
                            rect.left() + u as f32 * rect.width(),
                            rect.bottom() - 3.0 - e as f32 * (rect.height() - 6.0),
                        )
                    })
                    .collect();
                painter.extend(egui::Shape::dashed_line(
                    &pts,
                    egui::Stroke::new(1.2, egui::Color32::from_rgb(0x30, 0x30, 0xc0)),
                    3.0,
                    2.0,
                ));
                ui.end_row();
            }
        });
}

/// A Custom ease's curve, editable: drag a point or a handle (the ends stay at 0 and 1 in
/// time; points keep their order), double-click the curve to add a point there, Alt+click
/// a point to remove it. The edited ease when a change is let go.
fn custom_editor(
    ui: &mut egui::Ui,
    index: usize,
    tm: &ide_tween::ease::TimeMap,
    width: f32,
) -> Option<ide_tween::ease::TimeMap> {
    use ide_tween::ease::CustomPoint;
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(width, 90.0), egui::Sense::click_and_drag());
    let inner = rect.shrink(8.0);
    let to = |x: f64, y: f64| {
        egui::pos2(
            inner.left() + x as f32 * inner.width(),
            inner.bottom() - y as f32 * inner.height(),
        )
    };
    let from = |p: egui::Pos2| {
        (
            f64::from((p.x - inner.left()) / inner.width()),
            f64::from((inner.bottom() - p.y) / inner.height()),
        )
    };
    // The points being edited live in memory while a drag goes on.
    let id = ui.id().with(("custom-ease", index));
    let mut pts: Vec<CustomPoint> = ui
        .data(|d| d.get_temp::<Vec<(f64, f64, f64, f64, f64, f64)>>(id))
        .map(|v| {
            v.into_iter()
                .map(|(ax, ay, px, py, nx, ny)| CustomPoint {
                    anchor: (ax, ay),
                    previous: (px, py),
                    next: (nx, ny),
                })
                .collect()
        })
        .unwrap_or_else(|| tm.points.clone());
    let grab_id = ui.id().with(("custom-ease-grab", index));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, crate::theme::gray(245));
    painter.line_segment(
        [to(0.0, 0.0), to(1.0, 1.0)],
        egui::Stroke::new(0.5, crate::theme::gray(200)),
    );
    let shown = ide_tween::ease::TimeMap {
        kind: "Custom".into(),
        strength: tm.strength,
        points: pts.clone(),
    };
    let curve: Vec<egui::Pos2> = (0..=100)
        .map(|k| {
            let u = f64::from(k) / 100.0;
            to(u, shown.map(u, 100.0))
        })
        .collect();
    painter.add(egui::Shape::line(
        curve,
        egui::Stroke::new(1.4, egui::Color32::from_rgb(0x30, 0x90, 0x40)),
    ));
    let blue = egui::Color32::from_rgb(0x30, 0x60, 0xd0);
    for p in &pts {
        let a = to(p.anchor.0, p.anchor.1);
        for h in [p.previous, p.next] {
            if (h.0 - p.anchor.0).hypot(h.1 - p.anchor.1) > 1e-6 {
                painter.line_segment([a, to(h.0, h.1)], egui::Stroke::new(1.0, blue));
                painter.circle_filled(to(h.0, h.1), 3.0, blue);
            }
        }
        painter.rect_filled(
            egui::Rect::from_center_size(a, egui::vec2(6.0, 6.0)),
            0.0,
            blue,
        );
    }
    // (point, part: 0 anchor, 1 previous, 2 next) nearest the pointer.
    let near = |q: egui::Pos2, pts: &[CustomPoint]| {
        let mut best: Option<(f32, usize, u8)> = None;
        for (i, p) in pts.iter().enumerate() {
            for (part, at) in [(1u8, p.previous), (2, p.next), (0, p.anchor)] {
                let d = to(at.0, at.1).distance(q);
                if d < 7.0 && best.is_none_or(|b| d < b.0) {
                    best = Some((d, i, part));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    };
    let mut changed = false;
    if resp.drag_started()
        && let Some(q) = resp.interact_pointer_pos()
        && let Some(g) = near(q, &pts)
    {
        ui.data_mut(|d| d.insert_temp(grab_id, g));
    }
    let grab: Option<(usize, u8)> = ui.data(|d| d.get_temp(grab_id));
    if resp.dragged()
        && let (Some((i, part)), Some(q)) = (grab, resp.interact_pointer_pos())
    {
        let (x, y) = from(q);
        let n = pts.len();
        let lo = if i > 0 { pts[i - 1].anchor.0 } else { 0.0 };
        let hi = if i + 1 < n { pts[i + 1].anchor.0 } else { 1.0 };
        let p = &mut pts[i];
        match part {
            0 => {
                // The ends stay at the start and end of the tween.
                let nx = if i == 0 {
                    0.0
                } else if i + 1 == n {
                    1.0
                } else {
                    x.clamp(lo + 1e-3, hi - 1e-3)
                };
                let (dx, dy) = (nx - p.anchor.0, y - p.anchor.1);
                p.anchor = (nx, y);
                p.previous = (p.previous.0 + dx, p.previous.1 + dy);
                p.next = (p.next.0 + dx, p.next.1 + dy);
            }
            1 => p.previous = (x.clamp(lo, p.anchor.0), y),
            _ => p.next = (x.clamp(p.anchor.0, hi), y),
        }
        ui.data_mut(|d| {
            d.insert_temp(
                id,
                pts.iter()
                    .map(|p| {
                        (
                            p.anchor.0,
                            p.anchor.1,
                            p.previous.0,
                            p.previous.1,
                            p.next.0,
                            p.next.1,
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        });
    }
    if resp.drag_stopped() && grab.is_some() {
        changed = true;
    }
    if resp.double_clicked()
        && let Some(q) = resp.interact_pointer_pos()
    {
        let (x, _) = from(q);
        if x > 0.0 && x < 1.0 {
            let y = shown.map(x, 100.0);
            let at = pts.iter().position(|p| p.anchor.0 > x).unwrap_or(pts.len());
            pts.insert(
                at,
                CustomPoint {
                    anchor: (x, y),
                    previous: ((x - 0.1).max(0.0), y),
                    next: ((x + 0.1).min(1.0), y),
                },
            );
            changed = true;
        }
    }
    if resp.clicked()
        && ui.input(|i| i.modifiers.alt)
        && let Some(q) = resp.interact_pointer_pos()
        && let Some((i, 0)) = near(q, &pts)
        && i > 0
        && i + 1 < pts.len()
    {
        pts.remove(i);
        changed = true;
    }
    if !changed {
        return None;
    }
    ui.data_mut(|d| {
        d.remove::<Vec<(f64, f64, f64, f64, f64, f64)>>(id);
        d.remove::<(usize, u8)>(grab_id);
    });
    let mut n = tm.clone();
    n.points = pts;
    Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is selected stays on its property when others come and go, and not on another
    /// tween's.
    #[test]
    fn selection_follows_its_property() {
        let motion = |ids: &[(&str, Option<usize>)]| ide_tween::motion::Motion {
            properties: ids
                .iter()
                .map(|(id, filter)| ide_tween::motion::Property {
                    filter: *filter,
                    id: (*id).into(),
                    enabled: true,
                    keyframes: vec![ide_tween::motion::Keyframe {
                        time: 0.0,
                        value: 0.0,
                        previous: (0.0, 0.0),
                        next: (0.0, 0.0),
                        roving: false,
                        color: None,
                    }],
                    time_map: None,
                })
                .collect(),
            ..Default::default()
        };
        let plain = motion(&[("Motion_X", None), ("Blur_BlurX", Some(0))]);
        let alpha = motion(&[
            ("Motion_X", None),
            ("Alpha_Amount", None),
            ("Blur_BlurX", Some(0)),
        ]);
        let mut v = View {
            selected: Some(1),
            key: Some((1, 0)),
            ..Default::default()
        };
        assert!(v.follow("a".into(), &plain));
        assert!(!v.follow("a".into(), &alpha));
        assert_eq!((v.selected, v.key), (Some(2), Some((2, 0))));
        assert!(!v.follow("a".into(), &plain));
        assert_eq!((v.selected, v.key), (Some(1), Some((1, 0))));
        // A second Blur after it, then the first one gone: which one is left isn't known.
        let two = motion(&[
            ("Motion_X", None),
            ("Blur_BlurX", Some(0)),
            ("Blur_BlurX", Some(1)),
        ]);
        v.follow("a".into(), &two);
        assert_eq!(v.selected, Some(1));
        v.follow("a".into(), &plain);
        assert_eq!(v.selected, None);
        v.selected = Some(0);
        assert!(!v.follow("b".into(), &plain));
        assert_eq!(v.selected, None);
    }
}
