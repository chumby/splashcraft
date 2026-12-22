//! Window ▸ Behaviors (Shift+F3): legacy 5.5's Behaviors panel, for ActionScript 2.0 documents. It
//! lists the behaviors of the selected button or movie clip instance (or, with nothing selected, of
//! the current frame): each one's event and action.
//! Add (+) offers the behaviors by category; one with a dialog asks for its settings first.
//! Delete (−) takes the selected one away; the arrows move it within its event; the Event
//! column moves it to another event. The behaviors are text in the scripts
//! (`ide_command::behaviors`); each change is one History step.
//!
//! The definitions are the settings folder's `Behaviors/*.xml` (legacy 5.5's own, copied from its
//! `Configuration/Behaviors`), else SplashCraft's built-in ones.

use crate::modal::{DialogButton as _, ShowModal as _};
use std::sync::mpsc;

use ide_command::ElementPath;
use ide_command::behaviors::{self as bh, Definition, Found};
use ide_model::{PageElement, TimelineRef};

use crate::session::{FrameSel, Session};
use crate::xmlui_ui::{DialogUi, TargetNode};

/// What the behaviors are added to.
#[derive(Debug, Clone, PartialEq)]
enum Owner {
    /// A button or movie clip instance; `button`: a button's.
    Instance(ElementPath, bool),
    /// A keyframe's script: timeline, layer, start frame.
    Frame(TimelineRef, usize, u32),
    /// A selection that isn't one button or movie clip instance: adding a behavior makes it a movie
    /// clip first, silently, as legacy 5.5 does.
    Convert,
}

/// The panel's state.
#[derive(Default)]
pub struct BehaviorsPanel {
    defs: Option<Vec<Definition>>,
    /// The selected row.
    selected: Option<usize>,
    /// A behavior's dialog while it is open: the definition, who it goes to, the dialog, and
    /// the behavior it edits (its index in the list; `None` adds one).
    dialog: Option<(usize, Owner, DialogUi, Option<usize>)>,
    /// Event ▸ On Key Press: the Keypress dialog, for this row, with the key pressed so far.
    key_dialog: Option<(usize, String)>,
    /// The open dialog's behavior goes to a selection just made a movie clip: the History
    /// steps there were before (its Cancel takes the conversion back).
    converted: Option<usize>,
}

/// The definitions: the settings folder's `Behaviors` folder, else the built-in ones; by
/// category, then name.
fn load() -> Vec<Definition> {
    let mut defs: Vec<Definition> = crate::extlib::settings_dir("Behaviors")
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")))
                .filter_map(|p| std::fs::read(p).ok())
                .filter_map(|b| bh::parse_definition(&String::from_utf8_lossy(&b)))
                .collect()
        })
        .unwrap_or_default();
    if defs.is_empty() {
        defs = bh::built_in();
    }
    defs.sort_by(|a, b| {
        (a.category.to_lowercase(), a.name.to_lowercase())
            .cmp(&(b.category.to_lowercase(), b.name.to_lowercase()))
    });
    defs
}

/// Who the panel shows: the selected instance, else the current frame; `Err`: why not.
fn owner(s: &Session) -> Result<(Owner, String), &'static str> {
    if crate::extlib::as_version(&s.doc) != 2 {
        return Err("Behaviors are only available in ActionScript 2.0 documents.");
    }
    match &s.selection[..] {
        [] => {}
        [er] => {
            let path = s.path(*er);
            if let Some(PageElement::SymbolInstance(i)) = ide_command::element(&s.doc, &path)
                && i.symbol_type.as_deref() != Some("graphic")
            {
                let lib = i.library_item_name.clone().unwrap_or_default();
                let name = i.name.clone().unwrap_or_default();
                let button = i.symbol_type.as_deref() == Some("button");
                return Ok((Owner::Instance(path, button), format!("{lib}, <{name}>")));
            }
            return Ok((Owner::Convert, "Non-symbol Selection".into()));
        }
        _ => return Ok((Owner::Convert, "Non-symbol Selection".into())),
    }
    if s.part().is_some() {
        return Ok((Owner::Convert, "Non-symbol Selection".into()));
    }
    let li = s.selected_layer.unwrap_or(0);
    let f = s.frame_sel.map_or(s.current().frame, |x| x.frames.0);
    let layer = s
        .timeline()
        .and_then(|t| t.layers.as_ref()?.iter().nth(li))
        .ok_or("No frame selected.")?;
    let fr = layer
        .frames
        .as_ref()
        .and_then(|fs| {
            fs.iter().find(|fr| {
                let i = fr.index.unwrap_or(0);
                i <= f && f < i + fr.duration()
            })
        })
        .ok_or("No frame selected.")?;
    let start = fr.index.unwrap_or(0);
    let lname = layer.name.clone().unwrap_or_default();
    Ok((
        Owner::Frame(s.current().timeline.clone(), li, start),
        format!("{lname} : Frame {}", start + 1),
    ))
}

fn script(s: &Session, o: &Owner) -> String {
    match o {
        Owner::Instance(p, _) => match ide_command::element(&s.doc, p) {
            Some(PageElement::SymbolInstance(i)) => i.script().unwrap_or_default(),
            _ => String::new(),
        },
        Owner::Convert => String::new(),
        Owner::Frame(tl, li, start) => s
            .doc
            .timeline(tl)
            .and_then(|t| t.layers.as_ref()?.iter().nth(*li))
            .and_then(|l| {
                l.frames
                    .as_ref()?
                    .iter()
                    .find(|f| f.index.unwrap_or(0) == *start)
            })
            .and_then(|f| f.script())
            .unwrap_or_default(),
    }
}

/// Writes `text` as the owner's script: one History step.
fn set_script(s: &mut Session, o: &Owner, text: String) {
    let r = match o {
        Owner::Instance(p, _) => {
            s.set_instance_at(p, ide_command::symbol::InstanceProp::Script(text))
        }
        Owner::Frame(_, li, start) => {
            let sel = FrameSel {
                layers: (*li, *li),
                frames: (*start, *start + 1),
            };
            let keep = s.frame_sel;
            let text = (!text.is_empty()).then_some(text);
            let r = s.frames_op(
                "Behaviors",
                sel,
                &ide_command::frames::Op::Script(*start, text),
            );
            s.frame_sel = keep;
            r
        }
        Owner::Convert => return,
    };
    if let Err(e) = r {
        log::warn!("Behaviors: {e}");
    }
}

/// The named movie clip instances a target list offers: `_root`, then each scene instance
/// (and, under it, those in its symbol), with paths relative to `owner` and absolute.
fn targets(s: &Session, owner: &Owner) -> Vec<TargetNode> {
    // The owner's place: the names from the root down.
    let here: Vec<String> = match owner {
        Owner::Instance(p, _) => match ide_command::element(&s.doc, p) {
            Some(PageElement::SymbolInstance(i)) if p.element.len() == 1 => {
                vec![i.name.clone().unwrap_or_default()]
            }
            _ => Vec::new(),
        },
        Owner::Frame(..) | Owner::Convert => Vec::new(),
    };
    let rel = |path: &[String]| {
        let common = here.iter().zip(path).take_while(|(a, b)| a == b).count();
        let mut out = String::from("this");
        for _ in common..here.len() {
            out.push_str("._parent");
        }
        for n in &path[common..] {
            out.push('.');
            out.push_str(n);
        }
        out
    };
    let mut out = vec![TargetNode {
        depth: 0,
        label: "_root".into(),
        relative: rel(&[]),
        absolute: "_root".into(),
    }];
    fn walk(
        s: &Session,
        tl: &TimelineRef,
        path: &mut Vec<String>,
        depth: usize,
        out: &mut Vec<TargetNode>,
        rel: &dyn Fn(&[String]) -> String,
    ) {
        if depth > 8 {
            return;
        }
        let Some(t) = s.doc.timeline(tl) else { return };
        let mut seen = std::collections::HashSet::new();
        for l in t.layers.iter().flat_map(|l| l.iter()) {
            for f in l.frames.iter().flat_map(|f| f.iter()) {
                for e in f.elements.iter().flat_map(|e| e.iter()) {
                    let PageElement::SymbolInstance(i) = e else {
                        continue;
                    };
                    let Some(n) = i.name.clone().filter(|n| !n.is_empty()) else {
                        continue;
                    };
                    if i.symbol_type.as_deref() == Some("graphic") || !seen.insert(n.clone()) {
                        continue;
                    }
                    path.push(n.clone());
                    out.push(TargetNode {
                        depth,
                        label: n,
                        relative: rel(path),
                        absolute: format!("_root.{}", path.join(".")),
                    });
                    if let Some(sym) = &i.library_item_name {
                        walk(
                            s,
                            &TimelineRef::Symbol(sym.clone()),
                            path,
                            depth + 1,
                            out,
                            rel,
                        );
                    }
                    path.pop();
                }
            }
        }
    }
    let scene = TimelineRef::Scene(s.current_scene());
    walk(s, &scene, &mut Vec::new(), 1, &mut out, &rel);
    out
}

impl BehaviorsPanel {
    fn defs(&mut self) -> &Vec<Definition> {
        self.defs.get_or_insert_with(load)
    }

    /// The panel's body.
    pub fn show(&mut self, ui: &mut egui::Ui, s: &mut Session) {
        let (who, title) = match owner(s) {
            Ok(x) => x,
            Err(why) => {
                ui.weak(why);
                return;
            }
        };
        let text = script(s, &who);
        let found = bh::parse(&text);
        if self.selected.is_some_and(|i| i >= found.len()) {
            self.selected = None;
        }
        let what = match &who {
            Owner::Instance(_, true) => "button",
            Owner::Instance(..) | Owner::Convert => "movieclip",
            Owner::Frame(..) => "frame",
        };
        let mut add: Option<usize> = None;
        let mut remove = false;
        let mut shift: Option<bool> = None;
        ui.horizontal(|ui| {
            let defs = self.defs().clone();
            ui.menu_button("+", |ui| {
                let mut cats: Vec<&str> = defs
                    .iter()
                    .filter(|d| !d.screen_only && d.applies_to(what))
                    .map(|d| d.category.as_str())
                    .collect();
                cats.dedup();
                for c in cats {
                    ui.menu_button(c, |ui| {
                        for (k, d) in defs.iter().enumerate() {
                            if d.category == c
                                && !d.screen_only
                                && d.applies_to(what)
                                && ui.button(&d.name).clicked()
                            {
                                add = Some(k);
                                ui.close();
                            }
                        }
                    });
                }
            })
            .response
            .on_hover_text("Add Behavior");
            if ui
                .add_enabled(self.selected.is_some(), egui::Button::new("−"))
                .on_hover_text("Delete Behavior")
                .clicked()
            {
                remove = true;
            }
            ui.label(&title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let can = |d: isize| {
                    self.selected.is_some_and(|i| {
                        let j = i as isize + d;
                        j >= 0
                            && (j as usize) < found.len()
                            && found[j as usize].handler == found[i].handler
                    })
                };
                if ui
                    .add_enabled(can(1), egui::Button::new("▼"))
                    .on_hover_text("Move Down")
                    .clicked()
                {
                    shift = Some(true);
                }
                if ui
                    .add_enabled(can(-1), egui::Button::new("▲"))
                    .on_hover_text("Move Up")
                    .clicked()
                {
                    shift = Some(false);
                }
            });
        });
        // The list: Events, Action.
        let mut new_event: Option<(usize, String)> = None;
        let mut edit: Option<usize> = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            egui::Grid::new("behaviors list")
                .num_columns(2)
                .striped(true)
                .min_col_width(110.0)
                .show(ui, |ui| {
                    ui.strong("Events");
                    ui.strong("Action");
                    ui.end_row();
                    for (k, f) in found.iter().enumerate() {
                        let sel = self.selected == Some(k);
                        match &f.event {
                            Some(ev) if sel => {
                                let mut cur = ev.clone();
                                egui::ComboBox::from_id_salt(("behavior event", k))
                                    .selected_text(bh::label_of(ev))
                                    .show_ui(ui, |ui| {
                                        for (label, e) in bh::EVENTS {
                                            if *e == "keyPress" {
                                                // Asks for the key first.
                                                if ui
                                                    .selectable_label(bh::is_key_press(ev), *label)
                                                    .clicked()
                                                {
                                                    self.key_dialog = Some((k, String::new()));
                                                }
                                            } else {
                                                ui.selectable_value(
                                                    &mut cur,
                                                    (*e).to_owned(),
                                                    *label,
                                                );
                                            }
                                        }
                                    });
                                if cur != *ev {
                                    new_event = Some((k, cur));
                                }
                            }
                            ev => {
                                let label = ev.as_deref().map_or("None".into(), bh::label_of);
                                if ui.selectable_label(sel, label).clicked() {
                                    self.selected = Some(k);
                                }
                            }
                        }
                        let action = self.action_name(f);
                        let r = ui.selectable_label(sel, action);
                        if r.clicked() {
                            self.selected = Some(k);
                        }
                        // A double-click on the Action: its dialog again, with its settings.
                        if r.double_clicked() {
                            self.selected = Some(k);
                            edit = Some(k);
                        }
                        ui.end_row();
                    }
                });
            ui.allocate_space(egui::vec2(ui.available_width(), 0.0));
        });
        if let Some(ev) = self.key_dialog_frame(ui.ctx())
            && let Some((k, _)) = self.key_dialog.take()
            && k < found.len()
        {
            new_event = ev.map(|key| (k, bh::key_press_event(&key)));
        }
        if let Some((k, ev)) = new_event {
            set_script(s, &who, bh::set_event(&text, &found[k], &ev));
            self.selected = bh::parse(&script(s, &who))
                .iter()
                .position(|g| g.marker == found[k].marker && g.event.as_deref() == Some(&ev));
        }
        if remove && let Some(i) = self.selected {
            set_script(s, &who, bh::remove(&text, &found[i]));
            self.selected = None;
        }
        if let (Some(down), Some(i)) = (shift, self.selected) {
            let j = if down { i + 1 } else { i - 1 };
            if let Some(t) = bh::swap(&text, i, j) {
                set_script(s, &who, t);
                self.selected = Some(j);
            }
        }
        if let Some(k) = add {
            self.begin_add(s, k, who);
        } else if let Some(i) = edit {
            self.begin_edit(s, &text, &found[i], i, who);
        }
    }

    /// The Keypress dialog (legacy 5.5's): its field takes the next key pressed, a character as
    /// itself or a named key as `‹Left›`. `Some` when it closes: the key on OK, `None` on Cancel.
    fn key_dialog_frame(&mut self, ctx: &egui::Context) -> Option<Option<String>> {
        let (_, key) = self.key_dialog.as_mut()?;
        let named = |k: egui::Key| {
            use egui::Key as K;
            Some(match k {
                K::ArrowLeft => "Left",
                K::ArrowRight => "Right",
                K::Home => "Home",
                K::End => "End",
                K::Insert => "Insert",
                K::Delete => "Delete",
                K::Backspace => "Backspace",
                K::Enter => "Enter",
                K::ArrowUp => "Up",
                K::ArrowDown => "Down",
                K::PageUp => "PageUp",
                K::PageDown => "PageDown",
                K::Tab => "Tab",
                K::Escape => "Escape",
                K::Space => "Space",
                _ => return None,
            })
        };
        // Every key goes to the field while the dialog is open.
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key {
                    key: k,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.alt => {
                    if let Some(n) = named(*k) {
                        *key = bh::key_name(n);
                    }
                    false
                }
                egui::Event::Text(t) => {
                    let mut c = t.chars();
                    if let (Some(ch), None) = (c.next(), c.next())
                        && ch != ' '
                        && !ch.is_control()
                    {
                        *key = ch.to_string();
                    }
                    false
                }
                egui::Event::Key { .. } => false,
                _ => true,
            });
        });
        let mut out = None;
        egui::Window::new("Keypress")
            .id(egui::Id::new("behaviors keypress"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Execute when this key is pressed:");
                    egui::Frame::new()
                        .fill(ui.visuals().extreme_bg_color)
                        .stroke(ui.visuals().widgets.inactive.bg_stroke)
                        .inner_margin(egui::Margin::symmetric(4, 2))
                        .show(ui, |ui| {
                            ui.set_min_width(80.0);
                            ui.label(key.as_str());
                        });
                });
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(!key.is_empty(), egui::Button::new("OK"))
                            .ok_clicked()
                        {
                            out = Some(Some(key.clone()));
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            out = Some(None);
                        }
                    });
                });
            });
        out
    }

    /// Edit: the behavior's definition's dialog with its settings read back from its text (as
    /// legacy 5.5 does on a double-click).
    fn begin_edit(&mut self, s: &mut Session, text: &str, f: &Found, i: usize, who: Owner) {
        let Some(k) = self
            .defs()
            .iter()
            .position(|d| d.marker().as_deref() == Some(f.marker.as_str()))
        else {
            return;
        };
        let def = self.defs()[k].clone();
        let Some(mut d) = def
            .dialog
            .as_deref()
            .and_then(|x| ide_jsfl::xmlui::parse(x).ok())
        else {
            return;
        };
        let read = def.values_of(&text[f.range.0..f.range.1]);
        for (id, v) in &def.properties {
            let now = read
                .as_ref()
                .and_then(|r| r.iter().find(|(k, _)| k == id).map(|x| x.1.clone()))
                .or_else(|| v.clone());
            if let Some(v) = now {
                d.values.insert(id.clone(), v);
            }
        }
        let (tx, _rx) = mpsc::channel();
        let mut ui = DialogUi::new(d, tx);
        ui.targets = targets(s, &who);
        self.dialog = Some((k, who, ui, Some(i)));
    }

    /// The Action column: the definition's name for the behavior's marker, else the marker.
    fn action_name(&mut self, f: &Found) -> String {
        let defs = self.defs();
        defs.iter()
            .find(|d| d.marker().as_deref() == Some(f.marker.as_str()))
            .map_or_else(
                || {
                    f.marker
                        .trim_start_matches('/')
                        .trim_end_matches(" Behavior")
                        .to_owned()
                },
                |d| d.name.clone(),
            )
    }

    /// Add: the definition's dialog first, if it has one.
    fn begin_add(&mut self, s: &mut Session, k: usize, who: Owner) {
        let def = self.defs()[k].clone();
        // A non-symbol selection: a movie clip "Symbol N", registered at its centre, first.
        self.converted = None;
        let who = if who == Owner::Convert {
            let steps = s.history.position();
            let name = ide_command::symbol::next_name(&s.doc);
            let centre = ide_command::symbol::Registration { col: 1, row: 1 };
            let kind = ide_command::symbol::Kind::MovieClip;
            if let Err(e) = s.convert_to_symbol(&name, kind, centre, crate::session::now()) {
                log::warn!("behavior: {e}");
                return;
            }
            let Some(&er) = s.selection.first() else {
                return;
            };
            self.converted = Some(steps);
            Owner::Instance(s.path(er), false)
        } else {
            who
        };
        let dialog = def
            .dialog
            .as_deref()
            .and_then(|x| ide_jsfl::xmlui::parse(x).ok());
        match dialog {
            Some(mut d) => {
                for (id, v) in &def.properties {
                    if let Some(v) = v {
                        d.values.insert(id.clone(), v.clone());
                    }
                }
                let (tx, _rx) = mpsc::channel();
                let mut ui = DialogUi::new(d, tx);
                ui.targets = targets(s, &who);
                self.dialog = Some((k, who, ui, None));
            }
            None => self.finish_add(s, &def, &who, &|_| None),
        }
    }

    fn finish_add(
        &mut self,
        s: &mut Session,
        def: &Definition,
        who: &Owner,
        values: &dyn Fn(&str) -> Option<String>,
    ) {
        let text = def.expand(values);
        let event = match who {
            Owner::Frame(..) | Owner::Convert => None,
            Owner::Instance(..) => Some(
                def.default_event
                    .as_deref()
                    .and_then(bh::event_of)
                    .unwrap_or("release"),
            ),
        };
        let old = script(s, who);
        let new = bh::add(&old, event, &text);
        set_script(s, who, new);
        // The new one: first in its handler.
        let marker = def.marker();
        self.selected = bh::parse(&script(s, who))
            .iter()
            .position(|f| Some(&f.marker) == marker.as_ref() && f.event.as_deref() == event);
    }

    /// A behavior's dialog, while it is open (drawn over the app).
    pub fn dialog(&mut self, ctx: &egui::Context, s: &mut Session) {
        let Some((k, who, d, editing)) = &mut self.dialog else {
            return;
        };
        let Some(ev) = crate::xmlui_ui::show(ctx, d) else {
            return;
        };
        // Changes and buttons stay in the dialog (behaviors' dialogs have no scripts).
        if !matches!(
            ev,
            ide_jsfl::xmlui::Event::Accept(_) | ide_jsfl::xmlui::Event::Cancel
        ) {
            return;
        }
        let (k, who, editing) = (*k, who.clone(), *editing);
        self.dialog = None;
        // Cancel: a selection made a movie clip for it goes back to what it was.
        let converted = self.converted.take();
        if let (ide_jsfl::xmlui::Event::Cancel, Some(steps)) = (&ev, converted) {
            s.take_back_to(steps);
        }
        if let ide_jsfl::xmlui::Event::Accept(values) = ev {
            let def = self.defs()[k].clone();
            match editing {
                Some(i) => {
                    let old = script(s, &who);
                    if let Some(f) = bh::parse(&old).get(i) {
                        let text = def.expand(&|id| values.get(id).cloned());
                        set_script(s, &who, bh::replace(&old, f, &text));
                        self.selected = Some(i);
                    }
                }
                None => self.finish_add(s, &def, &who, &|id| values.get(id).cloned()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A behavior added to a shape (AS2) makes it a movie clip "Symbol 1" first, silently; a
    /// behavior's dialog cancelled takes that back.
    #[test]
    fn behavior_on_a_shape_converts_it() {
        let ctx = egui::Context::default();
        let mut app = crate::App::headless();
        let new = |app: &mut crate::App| {
            app.run(&ctx, crate::Command::New);
            let s = app.session.as_mut().unwrap();
            s.run_jsfl(
                "var d = fl.getDocumentDOM(); d.asVersion = 2;
                 d.addNewRectangle({left:100, top:100, right:200, bottom:180}, 0);
                 d.selectAll();",
            )
            .unwrap();
            s.history.clear();
            s.selection = vec![ide_render::ElementRef {
                layer: 0,
                keyframe: 0,
                element: 0,
            }];
        };
        new(&mut app);
        let s = app.session.as_mut().unwrap();
        assert_eq!(
            owner(s).unwrap(),
            (Owner::Convert, "Non-symbol Selection".into())
        );
        let mut p = BehaviorsPanel::default();
        let defs = p.defs().clone();
        let plain = defs
            .iter()
            .position(|d| d.dialog.is_none() && d.applies_to("movieclip"))
            .unwrap();
        let dialog = defs
            .iter()
            .position(|d| d.dialog.is_some() && d.applies_to("movieclip"))
            .unwrap();
        // No dialog: converted, the behavior on the new clip.
        p.begin_add(s, plain, Owner::Convert);
        let (who, title) = owner(s).unwrap();
        assert!(matches!(who, Owner::Instance(_, false)), "{who:?}");
        assert!(title.starts_with("Symbol 1, "), "{title}");
        assert!(!bh::parse(&script(s, &who)).is_empty());
        let Owner::Instance(path, _) = &who else {
            panic!()
        };
        let Some(PageElement::SymbolInstance(i)) = ide_command::element(&s.doc, path) else {
            panic!()
        };
        assert_eq!(i.symbol_type, None, "a movie clip");
        // A dialog cancelled: the shape again, no steps.
        new(&mut app);
        let s = app.session.as_mut().unwrap();
        p.begin_add(s, dialog, Owner::Convert);
        assert!(p.dialog.is_some());
        assert_eq!(s.history.done().len(), 1);
        if let Some(n) = p.converted.take() {
            s.take_back_to(n);
        }
        assert_eq!(s.history.done().len(), 0);
        let f = ide_command::FramePath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        let l = ide_command::list_ref(&s.doc, &f).flatten().unwrap();
        assert!(matches!(
            l.items[..],
            [ide_model::Item::Typed(PageElement::Shape(_))]
        ));
    }

    /// The Keypress dialog's field: the last key pressed, named keys as `‹Left›`.
    #[test]
    fn keypress_dialog_takes_keys() {
        let ctx = egui::Context::default();
        let mut p = BehaviorsPanel {
            key_dialog: Some((0, String::new())),
            ..Default::default()
        };
        let key = |k| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut run = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            };
            let mut out = None;
            let mut o = ctx.run_ui(input, |ui| out = p.key_dialog_frame(ui.ctx()));
            o.textures_delta.clear();
            (out, p.key_dialog.clone().unwrap().1)
        };
        assert_eq!(run(vec![]), (None, String::new()));
        assert_eq!(
            run(vec![key(egui::Key::A), egui::Event::Text("a".into())]).1,
            "a"
        );
        assert_eq!(
            run(vec![key(egui::Key::ArrowLeft)]).1,
            "\u{2039}Left\u{203A}"
        );
        assert_eq!(
            run(vec![key(egui::Key::Space), egui::Event::Text(" ".into())]).1,
            "\u{2039}Space\u{203A}"
        );
    }
}
