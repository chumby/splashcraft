//! Modal dialogs, as legacy 5.5's are: while one is open nothing behind it takes the mouse or the
//! keys, Enter is its default button and Escape its Cancel.
//!
//! - [`ShowModal::show_modal`] shows an `egui::Window` as a dialog, [`alert`] an alert. The
//!   topmost one takes the keys.
//! - [`DialogButton::ok_clicked`] and [`DialogButton::cancel_clicked`] on its buttons: clicked,
//!   or their key pressed.
//! - The app calls [`suspend`] before it draws the panels and [`resume`] before it draws the
//!   dialogs: the panels read much of their input straight from the context, which egui's modal
//!   layers don't hold back. A dialog a panel draws itself gets it nevertheless.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use egui::{Context, InnerResponse, InputState, Key, LayerId, Response, Ui, Window};

#[derive(Default)]
struct State {
    /// The pass each dialog was last drawn in.
    drawn: HashMap<LayerId, u64>,
    /// Enter or Escape pressed in a dialog, and the pass: its buttons' in the next one, unless
    /// something in the dialog took the key ([`take_keys`]; Enter: a field of several lines, a
    /// focused button).
    pressed: Option<(LayerId, u64, bool, bool)>,
    /// The dialogs being drawn, inner ones last: Enter, Escape for their buttons.
    keys: Vec<(bool, bool)>,
    /// The input held back from the panels.
    held: Option<InputState>,
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<State>>);

fn shared(ctx: &Context) -> Shared {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Shared>(egui::Id::NULL).clone())
}

impl Shared {
    fn get(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether a dialog is open (as of the last frame).
pub fn is_open(ctx: &Context) -> bool {
    ctx.memory(|m| m.top_modal_layer()).is_some()
}

/// With a dialog open, or `busy` (a script runs): the panels drawn from here to [`resume`] see
/// no mouse and no keys.
pub fn suspend(ctx: &Context, busy: bool) {
    if !busy && !is_open(ctx) {
        return;
    }
    let real = ctx.input_mut(|i| {
        let real = i.clone();
        i.pointer = Default::default();
        i.events.clear();
        i.raw.events.clear();
        i.keys_down.clear();
        i.modifiers = Default::default();
        i.smooth_scroll_delta = egui::Vec2::ZERO;
        real
    });
    shared(ctx).get().held = Some(real);
}

pub fn resume(ctx: &Context) {
    let held = shared(ctx).get().held.take();
    if let Some(real) = held {
        ctx.input_mut(|i| *i = real);
    }
}

/// Runs `f` with the input [`suspend`] holds back.
fn with_input<R>(ctx: &Context, f: impl FnOnce() -> R) -> R {
    let state = shared(ctx);
    let held = state.get().held.take();
    let Some(real) = held else {
        return f();
    };
    let without = ctx.input_mut(|i| std::mem::replace(i, real));
    let r = f();
    let real = ctx.input_mut(|i| std::mem::replace(i, without));
    state.get().held = Some(real);
    r
}

/// A dialog's contents.
fn inside<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    let (layer, pass) = (ui.layer_id(), ctx.cumulative_pass_nr());
    let top = ctx.memory(|m| m.top_modal_layer()) == Some(layer);
    ctx.memory_mut(|m| m.set_modal_layer(layer));
    let state = shared(&ctx);
    let was = state.get().drawn.insert(layer, pass);
    // Just opened: whatever had the focus behind it lets go.
    if was.is_none_or(|p| p + 1 < pass) {
        ctx.memory_mut(|m| {
            if let Some(f) = m.focused() {
                m.surrender_focus(f);
            }
        });
    }
    // A menu or combo box open in it takes the keys itself.
    let (mut enter, mut escape) = (false, false);
    if top && !egui::Popup::is_any_open(&ctx) {
        (enter, escape) = ctx.input(|i| {
            let plain = !i.modifiers.command && !i.modifiers.alt;
            (
                plain && i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
    }
    let kept = ctx.memory(|m| m.focused()).is_some();
    let mut s = state.get();
    let (ok, cancel) = match s.pressed {
        Some((l, p, enter, escape)) if l == layer => {
            s.pressed = None;
            (p + 1 == pass && enter && !kept, p + 1 == pass && escape)
        }
        _ => (false, false),
    };
    if enter || escape {
        s.pressed = Some((layer, pass, enter, escape));
        ctx.request_repaint();
    }
    s.keys.push((ok, cancel));
    drop(s);
    let r = add(ui);
    state.get().keys.pop();
    r
}

/// Enter or Escape pressed in this frame was for something in the dialog (a list's cell being
/// edited, a pop-up), not for its buttons.
pub fn take_keys(ctx: &Context) {
    shared(ctx).get().pressed = None;
}

/// A list's cell `r` with the text `text`, as legacy 5.5's: Enter ends the typing and leaves the
/// dialog open (a second one is its OK), Tab goes to the next cell, its text selected. Escape stays
/// the dialog's Cancel.
pub fn cell(r: &Response, text: &str) {
    if r.lost_focus() && r.ctx.input(|i| i.key_pressed(Key::Enter)) {
        take_keys(&r.ctx);
    }
    let mouse = |i: &InputState| i.pointer.any_down() || i.pointer.any_released();
    if r.gained_focus() && !r.ctx.input(mouse) {
        let mut st = egui::text_edit::TextEditState::load(&r.ctx, r.id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(text.chars().count()),
        )));
        st.store(&r.ctx, r.id);
    }
}

pub trait ShowModal {
    /// Shows the window as a dialog.
    fn show_modal<R>(
        self,
        ctx: &Context,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>>;
}

impl ShowModal for Window<'_> {
    fn show_modal<R>(
        self,
        ctx: &Context,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        with_input(ctx, || self.show(ctx, |ui| inside(ui, add)))
    }
}

/// An alert, in the middle of the window.
pub fn alert<R>(
    ctx: &Context,
    id: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    with_input(ctx, || {
        egui::Modal::new(egui::Id::new(id)).show(ctx, |ui| inside(ui, add))
    })
}

pub trait DialogButton {
    /// The dialog's default button: clicked, or Enter pressed.
    fn ok_clicked(&self) -> bool;
    /// Its Cancel button: clicked, or Escape pressed.
    fn cancel_clicked(&self) -> bool;
    /// Its only button: clicked, or either key pressed.
    fn only_clicked(&self) -> bool {
        self.ok_clicked() || self.cancel_clicked()
    }
}

fn keys(r: &Response) -> (bool, bool) {
    let k = shared(&r.ctx).get().keys.last().copied();
    k.filter(|_| r.enabled()).unwrap_or_default()
}

impl DialogButton for Response {
    fn ok_clicked(&self) -> bool {
        self.clicked() || keys(self).0
    }

    fn cancel_clicked(&self) -> bool {
        self.clicked() || keys(self).1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[derive(Default)]
    struct Seen {
        ok: u32,
        cancel: u32,
        inner: u32,
        behind: u32,
    }

    /// A panel that reads keys, a dialog with a field, and on it perhaps an alert.
    fn frame(ctx: &Context, events: Vec<egui::Event>, lines: bool, inner: bool, seen: &mut Seen) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut text = String::new();
        let mut out = ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            suspend(&ctx, false);
            if ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape)) {
                seen.behind += 1;
            }
            resume(&ctx);
            Window::new("dialog").show_modal(&ctx, |ui| {
                if lines {
                    ui.text_edit_multiline(&mut text).request_focus();
                } else {
                    ui.text_edit_singleline(&mut text);
                }
                seen.ok += u32::from(ui.button("OK").ok_clicked());
                seen.cancel += u32::from(ui.button("Cancel").cancel_clicked());
            });
            if inner {
                alert(&ctx, "alert", |ui| {
                    seen.inner += u32::from(ui.button("OK").ok_clicked());
                });
            }
        });
        out.textures_delta.clear();
    }

    fn run(lines: bool, inner: bool, key: Key) -> Seen {
        let ctx = Context::default();
        let mut seen = Seen::default();
        for _ in 0..3 {
            frame(&ctx, vec![], lines, inner, &mut seen);
        }
        frame(&ctx, vec![press(key)], lines, inner, &mut seen);
        for _ in 0..3 {
            frame(&ctx, vec![], lines, inner, &mut seen);
        }
        seen
    }

    #[test]
    fn enter_and_escape_reach_the_dialog_alone() {
        let s = run(false, false, Key::Enter);
        assert_eq!((s.ok, s.cancel, s.behind), (1, 0, 0));
        let s = run(false, false, Key::Escape);
        assert_eq!((s.ok, s.cancel, s.behind), (0, 1, 0));
    }

    /// Enter in a field of several lines is the field's.
    #[test]
    fn enter_in_a_long_field_is_a_new_line() {
        assert_eq!(run(true, false, Key::Enter).ok, 0);
    }

    /// The alert on top takes the key, not the dialog under it.
    #[test]
    fn the_topmost_takes_the_keys() {
        let s = run(false, true, Key::Enter);
        assert_eq!((s.ok, s.inner), (0, 1));
        assert_eq!(run(false, true, Key::Escape).cancel, 0);
    }
}
