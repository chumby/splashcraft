//! Work that could be lost: the app driven as a user does, by clicks and keys.
use super::*;
use egui::{Event, Key, Modifiers, pos2, vec2};
use ide_command::filters::{Op, Value, get, new_filter};

pub(crate) struct Ui {
    pub(crate) ctx: egui::Context,
    pub(crate) app: App,
    editor_open: bool,
}

impl Ui {
    /// The app on a new document `js` has run on (`d` the document, `t` its timeline).
    pub(crate) fn new(js: &str) -> Ui {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = App::headless();
        app.run(&ctx, Command::New);
        let mut u = Ui {
            ctx,
            app,
            editor_open: false,
        };
        u.js(js);
        u.s().selection.clear();
        u.s().history.clear();
        u.s().tool = session::Tool::Selection;
        for _ in 0..3 {
            u.frame(vec![]);
        }
        u
    }

    pub(crate) fn js(&mut self, js: &str) {
        let js = format!("var d = fl.getDocumentDOM(), t = d.getTimeline();\n{js}");
        self.s().run_jsfl(&js).unwrap();
    }

    pub(crate) fn s(&mut self) -> &mut session::Session {
        self.app.session.as_mut().unwrap()
    }

    /// One frame; the texts drawn, with their centres.
    pub(crate) fn frame(&mut self, events: Vec<Event>) -> Vec<(String, egui::Pos2)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(1600.0, 1800.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = self.ctx.run_ui(input, |ui| self.app.draw(ui));
        out.textures_delta.clear();
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.0))
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn button(&mut self, pos: egui::Pos2, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }

    pub(crate) fn click(&mut self, at: egui::Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.button(at, true);
        self.button(at, false);
        self.frame(vec![]);
        self.frame(vec![]);
    }

    pub(crate) fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
        self.frame(vec![]);
    }

    /// The middle of the drawn text `t`.
    pub(crate) fn find(&mut self, t: &str) -> egui::Pos2 {
        self.frame(vec![]);
        let all = self.frame(vec![]);
        all.iter()
            .find(|x| x.0 == t)
            .unwrap_or_else(|| panic!("{t:?} not in {all:?}"))
            .1
    }

    /// Clicks at `at`, and types `text` in place of what the field there has.
    pub(crate) fn type_at(&mut self, at: egui::Pos2, text: &str) {
        self.click(at);
        self.key(Key::A, Modifiers::COMMAND);
        self.frame(vec![Event::Text(text.into())]);
        self.frame(vec![]);
    }

    /// The window's point for the stage's `(x, y)`.
    pub(crate) fn stage(&mut self, x: f64, y: f64) -> egui::Pos2 {
        let (a, b) = (pos2(700.0, 500.0), pos2(800.0, 600.0));
        let mut at = [(0.0, 0.0); 2];
        for (k, p) in [a, b].into_iter().enumerate() {
            self.frame(vec![Event::PointerMoved(p)]);
            self.frame(vec![]);
            at[k] = self.app.stage.pointer.expect("the stage").0;
        }
        let [p, q] = at;
        pos2(
            a.x + ((x - p.0) / (q.0 - p.0)) as f32 * 100.0,
            a.y + ((y - p.1) / (q.1 - p.1)) as f32 * 100.0,
        )
    }

    pub(crate) fn select(&mut self, element: usize) {
        self.s().selection = vec![el(element)];
        self.frame(vec![]);
        self.frame(vec![]);
    }

    pub(crate) fn steps(&mut self) -> usize {
        self.s().history.position()
    }

    /// The scripts of layer 1's keyframes.
    pub(crate) fn scripts(&mut self) -> Vec<String> {
        let d = self.s().doc.clone();
        let t = d.timeline(&ide_model::TimelineRef::Scene(0)).unwrap();
        let l = t.layers.as_ref().unwrap().iter().next().unwrap();
        let f = l.frames.iter().flat_map(|f| f.iter());
        f.map(|f| f.script().unwrap_or_default()).collect()
    }

    pub(crate) fn editor(&mut self) {
        let actions = App::menu_command("Window", "Actions").unwrap();
        let ctx = self.ctx.clone();
        if !self.editor_open {
            self.app.run(&ctx, actions);
            self.editor_open = true;
        }
        for _ in 0..3 {
            self.frame(vec![]);
        }
        self.ctx
            .memory_mut(|m| m.request_focus(actions::editor_id()));
        self.frame(vec![]);
        self.frame(vec![]);
        assert!(self.app.actions.typing(&ctx));
    }

    pub(crate) fn leave_editor(&mut self) {
        self.ctx
            .memory_mut(|m| m.surrender_focus(actions::editor_id()));
        self.app.commit_script();
        self.frame(vec![]);
        self.frame(vec![]);
    }

    pub(crate) fn instance(&mut self, element: usize) -> ide_model::SymbolInstance {
        let p = self.s().path(el(element));
        match ide_command::element(&self.s().doc, &p) {
            Some(ide_model::PageElement::SymbolInstance(i)) => i.clone(),
            e => panic!("{e:?}"),
        }
    }
}

pub(crate) fn el(element: usize) -> ide_render::ElementRef {
    ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element,
    }
}

/// Two movie clips, 60 by 60, at (100, 100) and (300, 200).
const CLIPS: &str = r#"
d.addNewRectangle({left:0,top:0,right:60,bottom:60}, 0, false, true);
d.selectAll(); d.convertToSymbol("movie clip", "Box", "top left");
d.selectAll(); d.deleteSelection();
d.library.addItemToDocument({x:130,y:130}, "Box");
d.library.addItemToDocument({x:330,y:230}, "Box");
"#;

/// A script typed while a group, or a drawing object holding a text, is being edited.
#[test]
fn a_script_typed_inside_a_group() {
    let rect = "{left:0,top:0,right:50,bottom:50}, 0";
    let mut u = Ui::new(&format!(
        "d.addNewRectangle({rect}); d.selectAll(); d.group();"
    ));
    assert!(u.s().enter_group(el(0)));
    u.editor();
    u.frame(vec![Event::Text("stop();".into())]);
    u.leave_editor();
    assert!(u.s().current().group.is_some(), "still in the group");
    assert_eq!(u.scripts(), ["stop();"]);

    let mut u = Ui::new(&format!(
        "fl.objectDrawingMode = true; d.addNewRectangle({rect}); fl.objectDrawingMode = false;"
    ));
    assert!(u.s().enter_drawing(el(0)));
    let frame = u.s().draw_frame().unwrap();
    let list = ide_command::list_ref(&u.s().doc, &frame).flatten().unwrap();
    let mut list = list.clone();
    list.push(ide_model::PageElement::Text(Default::default()));
    let cmd = ide_command::Command::SetElements {
        frame,
        elements: Some(list),
    };
    u.s().edit("Text", cmd).unwrap();
    u.editor();
    u.frame(vec![Event::Text("stop();".into())]);
    u.leave_editor();
    assert!(u.s().warning.is_none());
    assert!(u.s().current().group.is_some());
    assert_eq!(u.scripts(), ["stop();"]);
    // Leaving the drawing object, and Undo, keep it right.
    u.s().exit_group();
    u.s().keep_group(1);
    u.s().exit_group();
    assert_eq!(u.scripts(), ["stop();"]);
    while u.s().undo().is_some() {}
    assert_eq!(u.scripts(), [""]);
    while u.s().redo().is_some() {}
    assert_eq!(u.scripts(), ["stop();"]);
}

/// Ctrl+Z in the script editor doesn't bring in what it showed before.
#[test]
fn the_script_editor_undoes_its_own_script() {
    let mut u = Ui::new(
        "t.insertBlankKeyframe(1); t.layers[0].frames[0].actionScript = 'first();';
         t.layers[0].frames[1].actionScript = 'second();';",
    );
    u.s().click_frame(0, 0, true);
    u.editor();
    u.s().click_frame(0, 1, true);
    u.editor();
    u.key(Key::Z, Modifiers::COMMAND);
    u.leave_editor();
    assert_eq!(u.scripts(), ["first();", "second();"]);
    // What is typed in it can be undone.
    u.editor();
    u.frame(vec![Event::Text("x".into())]);
    for _ in 0..3 {
        u.frame(vec![]);
    }
    assert!(u.app.actions.text.contains('x'));
    u.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(u.app.actions.text, "second();");
    u.leave_editor();
    // Another document's.
    let ctx = u.ctx.clone();
    u.app.run(&ctx, Command::New);
    u.js("t.layers[0].frames[0].actionScript = 'other();';");
    u.frame(vec![]);
    u.editor();
    u.key(Key::Z, Modifiers::COMMAND);
    u.leave_editor();
    assert_eq!(u.scripts(), ["other();"]);
}

/// Ctrl+Z in Properties' fields doesn't bring in another object's value.
#[test]
fn a_field_undoes_its_own_object() {
    let mut u = Ui::new(&format!(
        "{CLIPS} t.layers[0].frames[0].elements[0].name = 'aaa';
         t.layers[0].frames[0].elements[1].name = 'bbb';"
    ));
    let n = u.steps();
    u.select(0);
    let at = u.find("aaa");
    u.click(at);
    u.select(1);
    let at = u.find("bbb");
    u.click(at);
    u.key(Key::Z, Modifiers::COMMAND);
    u.key(Key::Enter, Modifiers::NONE);
    assert_eq!(u.instance(1).name.as_deref(), Some("bbb"));
    assert_eq!(u.steps(), n);
}

/// Color Effect: showing it changes nothing, typing and dragging do, as one step.
#[test]
fn color_effect_fields() {
    let mut u = Ui::new(&format!(
        "{CLIPS} d.selection = [t.layers[0].frames[0].elements[0]]; d.setInstanceAlpha(60);"
    ));
    u.js("t.layers[0].frames[0].elements[1].x = 400;");
    u.s().undo();
    u.select(0);
    for _ in 0..20 {
        u.frame(vec![]);
    }
    assert!(u.s().redo().is_some(), "Redo is still there");
    let n = u.steps();
    let alpha = |u: &mut Ui| {
        let c = u.instance(0).color;
        c.as_ref().and_then(|w| w.get()).unwrap().alpha_multiplier
    };
    u.select(0);
    let at = u.find(" %") - vec2(12.0, 0.0);
    u.type_at(at, "33");
    u.key(Key::Enter, Modifiers::NONE);
    assert!((alpha(&mut u).unwrap() - 0.33).abs() < 0.01);
    assert_eq!(u.steps(), n + 1);
    // The slider, left of its field.
    let at = u.find(" %") - vec2(60.0, 0.0);
    u.button(at, true);
    for k in 1..5 {
        u.frame(vec![Event::PointerMoved(at - vec2(8.0 * k as f32, 0.0))]);
    }
    u.button(at - vec2(32.0, 0.0), false);
    u.frame(vec![]);
    u.frame(vec![]);
    assert_eq!(u.steps(), n + 2);
    // Advanced.
    u.s()
        .set_color_effect(ide_command::color_effect::Effect::Advanced {
            percent: [100.0, 90.0, 80.0, 70.0],
            offset: [1.0, 2.0, 3.0, 4.0],
        })
        .unwrap();
    let n = u.steps();
    // (Stored in 256ths.)
    let all = u.frame(vec![]);
    let at = all.iter().find(|x| x.0 == "3.0" || x.0 == "3").unwrap().1;
    u.type_at(at, "50");
    u.key(Key::Enter, Modifiers::NONE);
    let c = u.instance(0).color.unwrap().get().unwrap().blue_offset;
    assert_eq!((c, u.steps()), (Some(50.0), n + 1));
}

/// Accessibility: what is typed goes to the object it was typed for, wherever the click is
/// that ends it.
#[test]
fn accessibility_fields_keep_their_object() {
    for (x, y) in [(330.0, 230.0), (250.0, 20.0)] {
        let mut u = Ui::new(CLIPS);
        u.select(0);
        let ctx = u.ctx.clone();
        u.app.run(&ctx, Command::ShowPanel(9));
        let at = u.find("Name:") + vec2(60.0, 20.0);
        u.type_at(at, "hello");
        let at = u.stage(x, y);
        u.click(at);
        let name = |u: &mut Ui, k| {
            let p = u.s().path(el(k));
            let a = ide_command::accessibility::of_element(&u.s().doc, &p);
            a.map(|a| a.name).unwrap_or_default()
        };
        assert_eq!(name(&mut u, 0), "hello", "click at {x}, {y}");
        assert_eq!(name(&mut u, 1), "");
    }
}

/// Paste, Reset and a gradient's change leave the other filters' keyframes alone.
#[test]
fn tween_filters_keep_their_keyframes() {
    let js = format!(
        "{CLIPS} d.selection = [t.layers[0].frames[0].elements[1]]; d.deleteSelection();
         t.insertFrames(29); d.selectAll(); t.setSelectedFrames(0, 0);"
    );
    let mut u = Ui::new(&js);
    u.s().motion_tween(0, 0).unwrap();
    let key = |u: &mut Ui, f, i, n: &str, v| {
        u.s().set_frame(f);
        u.s().selection = vec![el(0)];
        u.s().filters_op(Op::Property(i, n.into(), v)).unwrap();
    };
    u.s().selection = vec![el(0)];
    u.s().filters_op(Op::Add("BlurFilter".into())).unwrap();
    u.s()
        .filters_op(Op::Add("GradientGlowFilter".into()))
        .unwrap();
    key(&mut u, 0, 0, "blurX", Value::Num(10.0));
    key(&mut u, 20, 0, "blurX", Value::Num(40.0));
    key(&mut u, 20, 1, "blurX", Value::Num(30.0));
    let blur = |u: &mut Ui, f: u32, i: usize| {
        let d = u.s().doc.clone();
        let t = d.timeline(&ide_model::TimelineRef::Scene(0)).unwrap();
        let l = t.layers.as_ref().unwrap().iter().next().unwrap();
        let fr = l.frames.as_ref().unwrap().iter().next().unwrap();
        let inst = ide_tween::xfl::motion_tween(fr, f).unwrap();
        let fs = get(&ide_model::PageElement::SymbolInstance(inst));
        fs[i].blur_x.unwrap().round()
    };
    assert_eq!((blur(&mut u, 0, 0), blur(&mut u, 20, 0)), (10.0, 40.0));
    u.s().set_frame(10);
    u.s().selection = vec![el(0)];
    let shadow = new_filter("DropShadowFilter");
    u.s().filters_op(Op::Append(vec![shadow])).unwrap();
    assert_eq!((blur(&mut u, 0, 0), blur(&mut u, 20, 0)), (10.0, 40.0));
    let stops = vec![(0x00FF00, 0.0, 0.0), (0x0000FF, 1.0, 1.0)];
    let v = Value::Gradient(stops);
    u.s()
        .filters_op(Op::Property(1, "gradient".into(), v))
        .unwrap();
    assert_eq!(blur(&mut u, 20, 1), 30.0);
    u.s().filters_op(Op::Reset(1)).unwrap();
    assert_eq!(blur(&mut u, 20, 1), 5.0);
    assert_eq!((blur(&mut u, 0, 0), blur(&mut u, 20, 0)), (10.0, 40.0));
    // A script that puts back what it read.
    u.js("d.selectAll(); d.setFilters(d.getFilters());");
    assert_eq!((blur(&mut u, 0, 0), blur(&mut u, 20, 0)), (10.0, 40.0));
}

/// A paste that is refused leaves the Library as it was.
#[test]
fn a_refused_paste_changes_nothing() {
    let mut u = Ui::new(CLIPS);
    let mut src = (*u.s().doc).clone();
    let item = ide_command::library::rename(&src, "Box", "Box2", 5).unwrap();
    ide_command::apply(&mut src, &item).unwrap();
    let item = ide_command::library::rename(&src, "Box2", "Box", 9).unwrap();
    ide_command::apply(&mut src, &item).unwrap();
    let s = src.symbols.get_mut("LIBRARY/Box.xml").unwrap();
    let t = s.item.timeline.as_mut().unwrap().iter_mut().next().unwrap();
    let f = t.layers.as_mut().unwrap().iter_mut().next().unwrap();
    f.frames
        .as_mut()
        .unwrap()
        .iter_mut()
        .next()
        .unwrap()
        .elements = None;
    let clip = ide_model::PageElement::SymbolInstance(u.instance(0));
    u.s().edit_symbol("Box");
    let (before, n) = (u.s().doc.clone(), u.steps());
    let how = ide_command::library::Conflict::Replace;
    let r = u.s().paste_with(&[clip], None, Some(&src), None, how);
    assert!(r.is_err());
    assert_eq!(u.steps(), n);
    assert!(u.s().doc.symbols == before.symbols);
}

/// Text being typed when another document comes in front is a step of its own.
#[test]
fn text_being_typed_when_a_document_opens() {
    let mut u = Ui::new("");
    u.s().tool = session::Tool::Text;
    let at = u.stage(100.0, 100.0);
    u.click(at);
    u.frame(vec![Event::Text("hello".into())]);
    u.frame(vec![]);
    assert!(u.s().text_edit.is_some());
    let other = ide_model::Document::new_blank("other");
    u.app.set_document("other.fla".into(), other);
    u.app.switch_document(0);
    assert!(u.s().text_edit.is_none());
    while u.s().undo().is_some() {}
    let d = u.s().doc.save();
    let dom = String::from_utf8(d.get("DOMDocument.xml").unwrap().to_vec()).unwrap();
    assert!(!dom.contains("hello"));
}

/// An uncompressed document whose symbols' names differ by capitals alone, or were changed so.
#[test]
fn a_folder_keeps_every_symbol() {
    let dir = std::env::temp_dir().join(format!("splashcraft-alike-{}", std::process::id()));
    let mut u = Ui::new(CLIPS);
    u.s().save_folder(&dir, "t").unwrap();
    let a = session::LibraryAction::Rename("Box".into(), "box".into());
    u.s().library_action(a).unwrap();
    u.s().save_folder(&dir, "t").unwrap();
    let files = |d: &std::path::Path| {
        let mut v: Vec<String> = (session::folder_files(d).unwrap().into_iter())
            .map(|x| x.0)
            .filter(|k| k.starts_with("LIBRARY/"))
            .collect();
        v.sort();
        v
    };
    assert_eq!(files(&dir), ["LIBRARY/box.xml"]);
    let d = session::load_path(&dir).unwrap();
    assert_eq!(d.symbols.len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The system's Quit (macOS: ⌘Q, the menus') asks about a changed document.
#[test]
fn the_systems_quit_asks() {
    let mut u = Ui::new("");
    u.s().dirty = true;
    let ctx = u.ctx.clone();
    opened::wake(&ctx);
    assert!(opened::quit());
    for _ in 0..3 {
        u.frame(vec![]);
    }
    assert!(matches!(u.app.save_prompt, Some(Discard::Quit)));
}
