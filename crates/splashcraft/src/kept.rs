//! Fields that show a value of the document and keep what is being typed or dragged until it
//! is confirmed: one History step, and never applied to something else.
//!
//! egui's fields edit a variable of the caller's. A variable made anew from the document in
//! every frame loses each character typed, and a dragged number is back at the old one when
//! the drag ends. Here the value stays in egui's memory, under an `id` that has to name what
//! is edited (see [`owner`]).

use egui::{Id, Response};

/// What Properties shows, for a field's id: the document, the timeline and the selection.
pub fn owner(s: &crate::session::Session) -> Id {
    let at = (&s.current().timeline, &s.selection);
    Id::new((&s.name, &s.file, format!("{at:?}")))
}

/// What the panels' fields are about. When it changes, they show something else.
#[derive(Clone, PartialEq)]
pub struct Place {
    session: u64,
    level: usize,
    timeline: ide_model::TimelineRef,
    frame: u32,
    layer: Option<usize>,
    frames: Option<crate::session::FrameSel>,
    selection: Vec<ide_render::ElementRef>,
}

impl Place {
    pub fn of(s: &crate::session::Session) -> Place {
        Place {
            session: s.id,
            level: s.path.len(),
            timeline: s.current().timeline.clone(),
            frame: s.current().frame,
            layer: s.selected_layer,
            frames: s.frame_sel,
            selection: s.selection.clone(),
        }
    }
}

/// Text editor `id` shows another text: what it held before can't be undone into it.
pub fn forget_undo(ctx: &egui::Context, id: Id) {
    if let Some(mut st) = egui::text_edit::TextEditState::load(ctx, id) {
        st.clear_undoer();
        st.store(ctx, id);
    }
}

/// The panels' fields show something else from now on ([`Place`]): none of them can undo into
/// what it showed before. egui keeps a field's Undo by its place in the window, not by what it
/// is about. The editors in `keep` have files or scripts of their own, and see to it
/// themselves.
pub fn forget_fields(ctx: &egui::Context, keep: &[Id]) {
    use egui::text_edit::TextEditState;
    let kept: Vec<(Id, TextEditState)> = keep
        .iter()
        .filter_map(|id| Some((*id, TextEditState::load(ctx, *id)?)))
        .collect();
    // The field being typed in keeps its cursor.
    let focused = ctx
        .memory(|m| m.focused())
        .filter(|id| !keep.contains(id))
        .and_then(|id| Some((id, TextEditState::load(ctx, id)?)));
    ctx.data_mut(|d| d.remove_by_type::<TextEditState>());
    for (id, st) in kept {
        st.store(ctx, id);
    }
    if let Some((id, mut st)) = focused {
        st.clear_undoer();
        st.store(ctx, id);
    }
}

/// Whether the edit of a focused field ends by a press somewhere else, before that press
/// selects something else on the stage. Menus don't count (the field's own text menu).
fn pressed_away(ui: &egui::Ui, r: &Response) -> bool {
    if !r.has_focus() || !ui.input(|i| i.pointer.any_pressed()) {
        return false;
    }
    let Some(at) = ui.input(|i| i.pointer.interact_pos()) else {
        return false;
    };
    let menu = (ui.ctx().layer_id_at(at)).is_some_and(|l| l.order >= egui::Order::Foreground);
    !r.rect.contains(at) && !menu
}

/// The edit of `id` after its field was shown holding `now`: what to apply, once, when it
/// ends (Enter, leaving the field, or the end of a drag).
fn settle<T>(ui: &egui::Ui, r: &Response, id: Id, now: T, cur: &T) -> Option<T>
where
    T: Clone + PartialEq + Send + Sync + 'static,
{
    let away = pressed_away(ui, r);
    if away {
        ui.memory_mut(|m| m.surrender_focus(r.id));
    }
    if away || r.lost_focus() || r.drag_stopped() {
        ui.data_mut(|d| d.remove::<T>(id));
        return (now != *cur).then_some(now);
    }
    if r.has_focus() || r.dragged() {
        ui.data_mut(|d| d.insert_temp(id, now));
        return None;
    }
    ui.data_mut(|d| d.remove::<T>(id));
    // Changed in another way (an accessibility tool).
    (r.changed() && now != *cur).then_some(now)
}

/// A text field showing `cur`; the new text when it is confirmed.
pub fn text(
    ui: &mut egui::Ui,
    id: Id,
    cur: &str,
    tip: &str,
    widget: impl for<'t> FnOnce(egui::TextEdit<'t>) -> egui::TextEdit<'t>,
) -> Option<String> {
    text_of(ui, id, cur, |ui, now| {
        let r = ui.add(widget(egui::TextEdit::singleline(now)));
        if tip.is_empty() {
            r
        } else {
            r.on_hover_text(tip)
        }
    })
}

/// The same, shown by `field`.
pub fn text_of(
    ui: &mut egui::Ui,
    id: Id,
    cur: &str,
    field: impl FnOnce(&mut egui::Ui, &mut String) -> Response,
) -> Option<String> {
    let cur = cur.to_owned();
    let mut now = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| cur.clone());
    let r = field(ui, &mut now);
    settle(ui, &r, id, now, &cur)
}

/// An instance's name; the new one, without spaces around it, when it is confirmed.
pub fn instance_name(
    ui: &mut egui::Ui,
    id: Id,
    cur: Option<&str>,
    tip: &str,
    width: f32,
) -> Option<String> {
    let cur = cur.unwrap_or_default();
    let id = id.with("instance name");
    text(ui, id, cur, tip, |t| {
        t.hint_text("<Instance Name>").desired_width(width)
    })
    .map(|n| n.trim().to_owned())
    .filter(|n| n != cur)
}

/// A number showing `cur`; the new one when it is confirmed or the drag ends.
pub fn number<N>(
    ui: &mut egui::Ui,
    id: Id,
    cur: N,
    tip: &str,
    widget: impl for<'v> FnOnce(egui::DragValue<'v>) -> egui::DragValue<'v>,
) -> Option<N>
where
    N: egui::emath::Numeric + Send + Sync + 'static,
{
    let mut now = ui.data(|d| d.get_temp::<N>(id)).unwrap_or(cur);
    let mut r = ui.add(widget(egui::DragValue::new(&mut now)));
    if !tip.is_empty() {
        r = r.on_hover_text(tip);
    }
    settle(ui, &r, id, now, &cur)
}

/// A slider in whole numbers over `range`, with its field, showing `cur`; the new value when it
/// is confirmed or the drag ends. `cur` may be between two of them (60% alpha is kept as
/// 154/256, which is 60.16%): that is no change.
pub fn slider(
    ui: &mut egui::Ui,
    id: Id,
    cur: f64,
    range: std::ops::RangeInclusive<f64>,
    suffix: &str,
    tip: &str,
) -> Option<f64> {
    let cur = cur.clamp(*range.start(), *range.end()).round();
    let mut now = ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(cur);
    let r = ui
        .add(egui::Slider::new(&mut now, range).suffix(suffix).integer())
        .on_hover_text(tip);
    // A press on the slider changes it before it counts as a drag.
    if r.is_pointer_button_down_on() {
        ui.data_mut(|d| d.insert_temp(id, now));
        return None;
    }
    settle(ui, &r, id, now, &cur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, pos2};

    /// Runs frames of one field; what it handed over, with the id of its owner.
    struct Run {
        ctx: egui::Context,
        time: f64,
        owner: u32,
        got: Vec<(u32, f64)>,
        names: Vec<(u32, String)>,
        rects: [egui::Rect; 2],
    }

    impl Run {
        fn new() -> Run {
            let mut r = Run {
                ctx: egui::Context::default(),
                time: 0.0,
                owner: 1,
                got: vec![],
                names: vec![],
                rects: [egui::Rect::NOTHING; 2],
            };
            r.frame(vec![]);
            r.frame(vec![]);
            r
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.5;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let (owner, ctx) = (self.owner, self.ctx.clone());
            let (mut n, mut t, mut rects) = (None, None, self.rects);
            let mut o = ctx.run_ui(input, |ui| {
                let id = Id::new(owner);
                rects[0] = ui
                    .scope(|ui| n = n.or(number(ui, id.with("n"), 5.0, "", |d| d.speed(1.0))))
                    .response
                    .rect;
                rects[1] = ui
                    .scope(|ui| t = t.take().or(instance_name(ui, id, Some("a"), "", 80.0)))
                    .response
                    .rect;
            });
            o.textures_delta.clear();
            self.rects = rects;
            self.got.extend(n.map(|n| (owner, n)));
            self.names.extend(t.map(|t| (owner, t)));
        }

        fn button(&mut self, pos: egui::Pos2, pressed: bool) {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }

        fn click(&mut self, pos: egui::Pos2) {
            self.button(pos, true);
            self.button(pos, false);
            self.frame(vec![]);
        }

        fn typed(&mut self, text: &str) {
            for c in text.chars() {
                self.frame(vec![Event::Text(c.to_string())]);
                self.frame(vec![]);
            }
        }

        fn enter(&mut self) {
            self.frame(vec![Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            self.frame(vec![]);
        }
    }

    #[test]
    fn a_dragged_number_is_handed_over_once() {
        let mut r = Run::new();
        let c = r.rects[0].center();
        r.button(c, true);
        for k in 1..5 {
            r.frame(vec![Event::PointerMoved(
                c + egui::vec2(k as f32 * 10.0, 0.0),
            )]);
        }
        assert!(r.got.is_empty(), "{:?}", r.got);
        r.button(c + egui::vec2(40.0, 0.0), false);
        r.frame(vec![]);
        assert_eq!(r.got.len(), 1, "{:?}", r.got);
        assert!(r.got[0].1 > 20.0, "{:?}", r.got);
    }

    #[test]
    fn a_typed_number_is_handed_over_once() {
        let mut r = Run::new();
        let c = r.rects[0].center();
        r.click(c);
        r.typed("50");
        assert!(r.got.is_empty(), "{:?}", r.got);
        r.enter();
        assert_eq!(r.got, [(1, 50.0)]);
    }

    /// A press on something else confirms the text for what it was typed for, before the
    /// press selects the other.
    #[test]
    fn a_press_elsewhere_confirms_for_the_first() {
        let mut r = Run::new();
        let c = r.rects[1].right_center() - egui::vec2(4.0, 0.0);
        r.click(c);
        r.typed("bc");
        r.button(pos2(300.0, 250.0), true);
        r.owner = 2;
        r.button(pos2(300.0, 250.0), false);
        r.typed("x");
        r.enter();
        assert_eq!(r.names, [(1, "abc".to_owned())]);
    }
}
