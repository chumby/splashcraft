//! XMLUI dialogs (JSFL `xmlPanel`, PLAN §12a J3) drawn with egui, and the worker thread
//! that runs a script while its dialogs show. The script's host sends each showing of a
//! dialog here and waits; the dialog sends back what the user did next ([`Event`]), and
//! the engine runs the dialog's handlers before showing it again.

// The web build runs scripts at once (no threads), so it shows no dialogs.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton, ShowModal};
use std::collections::BTreeMap;
use std::sync::mpsc;

use egui::{Color32, Ui};
use ide_jsfl::xmlui::{Control, Dialog, Event};

/// A dialog waiting for the user: its state as the script left it, the values as edited
/// here, and where the answer goes.
pub struct DialogUi {
    pub dialog: Dialog,
    values: BTreeMap<String, String>,
    reply: mpsc::Sender<Event>,
    /// A target list's instances (Behaviors' dialogs).
    pub targets: Vec<TargetNode>,
    /// A target list shows absolute paths (`_root.a.b`) rather than relative ones.
    absolute: bool,
}

/// An instance a target list offers: its depth in the tree, its label, and its paths.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetNode {
    pub depth: usize,
    pub label: String,
    pub relative: String,
    pub absolute: String,
}

impl DialogUi {
    pub fn new(dialog: Dialog, reply: mpsc::Sender<Event>) -> Self {
        Self {
            values: dialog.values.clone(),
            dialog,
            reply,
            targets: Vec::new(),
            absolute: false,
        }
    }

    /// Sends the user's answer; the dialog closes (until the script shows it again).
    pub fn answer(self, ev: Event) {
        let _ = self.reply.send(ev);
    }

    fn has(&self, id: &str, event: &str) -> bool {
        self.dialog
            .handlers
            .contains_key(&(id.to_owned(), event.to_owned()))
    }
}

/// Draws the dialog; returns the user's next event, if any this frame.
pub fn show(ctx: &egui::Context, d: &mut DialogUi) -> Option<Event> {
    let mut ev = None;
    let mut open = true;
    let title = if d.dialog.title.is_empty() {
        "Command".to_owned()
    } else {
        d.dialog.title.clone()
    };
    egui::Window::new(title)
        .id(egui::Id::new("xmlui-dialog"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show_modal(ctx, |ui| {
            let body = d.dialog.body.clone();
            for c in &body {
                control(ui, d, c, &mut ev);
            }
            ui.add_space(6.0);
            // Right-aligned, OK last (rightmost), as legacy 5.5 lays them out.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut buttons = d.dialog.buttons.clone();
                buttons.sort_by_key(|b| b != "accept");
                for b in buttons {
                    let (label, accept) = match b.as_str() {
                        "accept" => ("OK", true),
                        "cancel" => ("Cancel", false),
                        _ => continue,
                    };
                    let r = ui.button(label);
                    if (accept && r.ok_clicked()) || (!accept && r.cancel_clicked()) {
                        ev = Some(if accept {
                            Event::Accept(d.values.clone())
                        } else {
                            Event::Cancel
                        });
                    }
                }
            });
        });
    if !open {
        ev = Some(Event::Cancel);
    }
    ev
}

fn rgb(c: &str) -> [u8; 3] {
    let v =
        u32::from_str_radix(c.trim_start_matches('#').trim_start_matches("0x"), 16).unwrap_or(0);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Draws one control (and its children); a change with a handler, or a button, sets `ev`.
fn control(ui: &mut Ui, d: &mut DialogUi, c: &Control, ev: &mut Option<Event>) {
    let id_of = |c: &Control| -> Option<String> {
        match c {
            Control::TextBox { id, .. }
            | Control::CheckBox { id, .. }
            | Control::RadioGroup { id, .. }
            | Control::MenuList { id, .. }
            | Control::ListBox { id, .. }
            | Control::ColorChip { id }
            | Control::PopupSlider { id, .. }
            | Control::ChooseFile { id, .. }
            | Control::TargetList { id, .. } => Some(id.clone()),
            Control::Button { id, .. } | Control::Label { id, .. } => id.clone(),
            _ => None,
        }
    };
    let id = id_of(c);
    if let Some(i) = &id
        && d.dialog.hidden.get(i).copied().unwrap_or(false)
    {
        return;
    }
    let enabled = id
        .as_ref()
        .is_none_or(|i| !d.dialog.disabled.get(i).copied().unwrap_or(false));
    // A change (to a control with an onchange handler) goes back to the script at once.
    let changed = |d: &DialogUi, id: &str, ev: &mut Option<Event>| {
        if d.has(id, "change") || d.has(id, "command") {
            *ev = Some(Event::Change(id.to_owned(), d.values.clone()));
        }
    };
    ui.add_enabled_ui(enabled, |ui| match c {
        Control::VBox(cs) => {
            ui.vertical(|ui| {
                for c in cs {
                    control(ui, d, c, ev);
                }
            });
        }
        Control::HBox(cs) => {
            ui.horizontal(|ui| {
                for c in cs {
                    control(ui, d, c, ev);
                }
            });
        }
        Control::Grid(rows) => {
            egui::Grid::new(ui.next_auto_id())
                .num_columns(rows.iter().map(Vec::len).max().unwrap_or(1))
                .show(ui, |ui| {
                    for row in rows {
                        for c in row {
                            control(ui, d, c, ev);
                        }
                        ui.end_row();
                    }
                });
        }
        Control::Label { text, id } => {
            let t = id
                .as_ref()
                .and_then(|i| d.values.get(i).cloned())
                .unwrap_or_else(|| text.clone());
            ui.label(t);
        }
        Control::TextBox {
            id,
            size,
            multiline,
            max_length,
        } => {
            let mut v = d.values.get(id).cloned().unwrap_or_default();
            let w = size.map_or(160.0, |n| (n as f32 * 8.0).max(30.0));
            let mut edit = if *multiline {
                egui::TextEdit::multiline(&mut v)
            } else {
                egui::TextEdit::singleline(&mut v)
            }
            .desired_width(w);
            if let Some(m) = max_length {
                edit = edit.char_limit(*m);
            }
            let r = ui.add(edit);
            d.values.insert(id.clone(), v);
            if r.lost_focus() && r.changed() || r.lost_focus() && d.has(id, "change") {
                changed(d, id, ev);
            }
        }
        Control::CheckBox { id, label } => {
            let mut on = d.values.get(id).is_some_and(|v| v == "true");
            if ui.checkbox(&mut on, label.as_str()).changed() {
                d.values.insert(id.clone(), on.to_string());
                changed(d, id, ev);
            }
        }
        Control::RadioGroup { id, radios } => {
            let mut cur = d.values.get(id).cloned().unwrap_or_default();
            let mut any = false;
            ui.vertical(|ui| {
                for (label, value) in radios {
                    any |= ui.radio_value(&mut cur, value.clone(), label).changed();
                }
            });
            if any {
                d.values.insert(id.clone(), cur);
                changed(d, id, ev);
            }
        }
        Control::MenuList { id, editable } => {
            let items = d.dialog.items.get(id).cloned().unwrap_or_default();
            let cur = d.values.get(id).cloned().unwrap_or_default();
            let shown = items
                .iter()
                .find(|i| i.1 == cur)
                .map_or(cur.clone(), |i| i.0.clone());
            let mut pick = None;
            ui.horizontal(|ui| {
                if *editable {
                    let mut v = cur.clone();
                    if ui
                        .add(egui::TextEdit::singleline(&mut v).desired_width(120.0))
                        .changed()
                    {
                        pick = Some(v);
                    }
                }
                egui::ComboBox::from_id_salt(("xmlui-menu", id.as_str()))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (label, value) in &items {
                            if ui.selectable_label(*value == cur, label).clicked() {
                                pick = Some(value.clone());
                            }
                        }
                    });
            });
            if let Some(v) = pick {
                d.values.insert(id.clone(), v);
                changed(d, id, ev);
            }
        }
        Control::ListBox { id, rows } => {
            let items = d.dialog.items.get(id).cloned().unwrap_or_default();
            let cur = d.values.get(id).cloned().unwrap_or_default();
            let mut pick = None;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("xmlui-list", id.as_str()))
                    .max_height(*rows as f32 * 18.0)
                    .show(ui, |ui| {
                        for (label, value) in &items {
                            if ui.selectable_label(*value == cur, label).clicked() {
                                pick = Some(value.clone());
                            }
                        }
                    });
            });
            if let Some(v) = pick {
                d.values.insert(id.clone(), v);
                changed(d, id, ev);
            }
        }
        Control::ColorChip { id } => {
            let mut c = rgb(d.values.get(id).map_or("#000000", String::as_str));
            if crate::swatch_popup::rgb_button(ui, &mut c, crate::swatch_popup::PLAIN, None)
                .changed()
            {
                d.values
                    .insert(id.clone(), format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]));
                changed(d, id, ev);
            }
        }
        Control::PopupSlider { id, min, max } => {
            let mut v: f64 = d
                .values
                .get(id)
                .and_then(|v| v.parse().ok())
                .unwrap_or(*min);
            if ui.add(egui::Slider::new(&mut v, *min..=*max)).changed() {
                let s = if v.fract() == 0.0 {
                    format!("{}", v as i64)
                } else {
                    format!("{v}")
                };
                d.values.insert(id.clone(), s);
                changed(d, id, ev);
            }
        }
        Control::ChooseFile { id, .. } => {
            let mut v = d.values.get(id).cloned().unwrap_or_default();
            if ui
                .add(egui::TextEdit::singleline(&mut v).hint_text("file:///…"))
                .changed()
            {
                d.values.insert(id.clone(), v);
            }
        }
        Control::Button { id, label } => {
            if ui.button(label.as_str()).clicked() {
                *ev = Some(Event::Command(
                    id.clone().unwrap_or_default(),
                    d.values.clone(),
                ));
            }
        }
        Control::TargetList { id, .. } => {
            // The path, the instances' tree (clicked: its path), Relative / Absolute.
            let mut v = d.values.get(id).cloned().unwrap_or_default();
            if ui
                .add(egui::TextEdit::singleline(&mut v).desired_width(300.0))
                .changed()
            {
                d.values.insert(id.clone(), v.clone());
            }
            let mut pick = None;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(300.0);
                egui::ScrollArea::vertical()
                    .id_salt(("xmlui-targets", id.as_str()))
                    .max_height(110.0)
                    .show(ui, |ui| {
                        for (k, t) in d.targets.iter().enumerate() {
                            let path = if d.absolute { &t.absolute } else { &t.relative };
                            ui.horizontal(|ui| {
                                ui.add_space(t.depth as f32 * 14.0);
                                if ui.selectable_label(*path == v, &t.label).clicked() {
                                    pick = Some(k);
                                }
                            });
                        }
                    });
            });
            let before = d.absolute;
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.absolute, false, "Relative");
                ui.add_space(60.0);
                ui.radio_value(&mut d.absolute, true, "Absolute");
            });
            // The chosen instance's path in the other form, when the mode changes.
            if before != d.absolute
                && let Some(t) = d.targets.iter().find(|t| {
                    if before {
                        t.absolute == v
                    } else {
                        t.relative == v
                    }
                })
            {
                pick = d.targets.iter().position(|x| x == t);
            }
            if let Some(k) = pick {
                let t = &d.targets[k];
                let p = if d.absolute { &t.absolute } else { &t.relative };
                d.values.insert(id.clone(), p.clone());
                changed(d, id, ev);
            }
        }
        Control::Separator => {
            ui.separator();
        }
        Control::Spacer => {
            ui.add_space(8.0);
        }
        Control::Unsupported(tag) => {
            ui.colored_label(
                Color32::GRAY,
                format!("(a <{tag}> control is not supported here)"),
            );
        }
    });
}

/// What a script's thread asks the app to show, with where to send the answer.
#[cfg(not(target_arch = "wasm32"))]
enum Request {
    Dialog(Dialog, mpsc::Sender<Event>),
    /// `fl.browseForFileURL` / `browseForFolderURL`: the chosen path, `None` if cancelled.
    Browse(ide_jsfl::files::Browse, mpsc::Sender<Option<String>>),
    /// `document.testMovie`: a SWF to play in Test Movie's window (name, data, stage size).
    TestMovie(String, Vec<u8>, (f32, f32)),
    /// `swfPanel.call`: the panel's path, the callback, its arguments; the result back.
    SwfCall(
        String,
        String,
        Vec<serde_json::Value>,
        mpsc::Sender<Option<serde_json::Value>>,
    ),
    /// `swfPanel.setFocus`: the panel's path.
    SwfFocus(String),
}

/// A `swfPanel.call` waiting for the app: the panel's path, the callback, its arguments,
/// where the result goes.
#[cfg(not(target_arch = "wasm32"))]
pub type SwfCall = (
    String,
    String,
    Vec<serde_json::Value>,
    mpsc::Sender<Option<serde_json::Value>>,
);

/// A script running on its own thread (desktop), its dialogs shown by the app.
#[cfg(not(target_arch = "wasm32"))]
pub struct Job {
    /// The script's name, for messages.
    pub name: String,
    dialogs: mpsc::Receiver<Request>,
    /// What it did, and its engine's number: once for the script, once for each [`Fire`].
    outcomes: mpsc::Receiver<(ide_jsfl::Outcome, u64)>,
    done: Option<(ide_jsfl::Outcome, u64)>,
    fire: mpsc::Sender<Fire>,
    /// Its engine (`ide_jsfl::events`), once the script has ended with listeners left.
    pub engine: u64,
    /// Its listeners run, not the script.
    pub event: bool,
    /// Events to tell its listeners of.
    pub pending: Vec<&'static str>,
    /// The Tools panel it was given, to tell whether it changed it.
    pub toolbar: Option<String>,
    /// The documents its engine has: `Session::id` and revision.
    pub synced: Option<Vec<(u64, u64)>>,
    pub current: Option<DialogUi>,
    /// A file or folder the script asked for, waiting for the app's file dialog.
    pub browse: Option<(ide_jsfl::files::Browse, mpsc::Sender<Option<String>>)>,
    /// A movie the script asked to test, for the app to play.
    pub test_movie: Option<(String, Vec<u8>, (f32, f32))>,
    /// Window SWF panel calls it made, for the app to answer.
    pub swf_calls: Vec<SwfCall>,
    /// Window SWF panels it asked to focus (their paths).
    pub swf_focus: Vec<String>,
    /// The documents it was given (`window_group`) and their revisions, by place.
    pub docs: Vec<(u64, u64)>,
}

/// Events for a script's listeners (`fl.addEventListener`), and where the app is.
#[cfg(not(target_arch = "wasm32"))]
pub struct Fire {
    pub events: Vec<&'static str>,
    /// The documents, when they aren't as the engine has them.
    pub documents: Option<Vec<(String, ide_model::Document)>>,
    pub start: Option<ide_jsfl::edit::Start>,
    pub toolbar: ide_jsfl::edit::Toolbar,
    /// The pointer on the stage.
    pub pen: Option<(f64, f64)>,
}

/// The script's host: local files, and dialogs through the app.
#[cfg(not(target_arch = "wasm32"))]
struct ChannelHost {
    files: ide_jsfl::LocalFiles,
    /// The script's file, for `fl.scriptURI`.
    script_uri: Option<String>,
    dialogs: mpsc::Sender<Request>,
}

/// What scripts publish with, as File ▸ Publish has it: the ActionScript 2.0 class path (the
/// settings folder's `Classes`) and the "ActionScript 3.0" folder, published now.
#[cfg(not(target_arch = "wasm32"))]
pub fn script_publish_options() -> ide_publish::Options {
    let config = crate::spelling::config_dir();
    ide_publish::Options {
        class_paths: (crate::prefs::paths()
            .as2_folders(config.as_deref())
            .into_iter())
        .filter(|d| d.is_dir())
        .collect(),
        skins: config.as_ref().map(|d| d.join("FLVPlayback Skins")),
        as3_config: config
            .map(|d| d.join("ActionScript 3.0"))
            .filter(|d| d.is_dir()),
        publish_time: Some(
            chrono::Local::now()
                .format("%Y-%m-%dT%H:%M:%S%:z")
                .to_string(),
        ),
        ..Default::default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl ide_jsfl::Host for ChannelHost {
    #[cfg(not(target_family = "wasm"))]
    fn swf_frames(
        &mut self,
        swf: &[u8],
        stage: (f64, f64),
        scale: f64,
        transparent: bool,
        frames: &[u16],
    ) -> Result<Vec<(u16, Vec<u8>)>, String> {
        crate::swf_contents::frame_pngs(swf, stage, scale, transparent, frames)
    }
    fn read(&mut self, uri: &str) -> Option<Vec<u8>> {
        self.files.read(uri)
    }
    fn write(&mut self, uri: &str, data: &[u8], append: bool) -> bool {
        self.files.write(uri, data, append)
    }
    fn exists(&mut self, uri: &str) -> bool {
        self.files.exists(uri)
    }
    fn create_folder(&mut self, uri: &str) -> bool {
        self.files.create_folder(uri)
    }
    fn list_folder(&mut self, uri: &str) -> Option<Vec<(String, bool)>> {
        self.files.list_folder(uri)
    }
    fn remove(&mut self, uri: &str) -> bool {
        self.files.remove(uri)
    }
    fn file_info(&mut self, uri: &str) -> Option<ide_jsfl::files::FileInfo> {
        self.files.file_info(uri)
    }
    fn script_uri(&mut self) -> Option<String> {
        self.script_uri.clone()
    }
    /// `fl.configURI`: the settings folder (its Motion Presets and the like).
    fn config_uri(&mut self) -> Option<String> {
        crate::swf_panels::config_uri()
    }
    fn publish_options(&mut self) -> ide_publish::Options {
        script_publish_options()
    }
    fn dialog(&mut self, d: &Dialog) -> Event {
        let (tx, rx) = mpsc::channel();
        if self.dialogs.send(Request::Dialog(d.clone(), tx)).is_err() {
            return Event::Cancel;
        }
        rx.recv().unwrap_or(Event::Cancel)
    }
    fn browse(&mut self, r: &ide_jsfl::files::Browse) -> Option<String> {
        let (tx, rx) = mpsc::channel();
        self.dialogs.send(Request::Browse(r.clone(), tx)).ok()?;
        rx.recv().ok().flatten()
    }
    fn test_movie(&mut self, name: &str, swf: &[u8], size: (f32, f32)) {
        let _ = self
            .dialogs
            .send(Request::TestMovie(name.to_owned(), swf.to_vec(), size));
    }
    fn swf_panel_call(
        &mut self,
        path: &str,
        function: &str,
        args: &[serde_json::Value],
    ) -> Option<serde_json::Value> {
        let (tx, rx) = mpsc::channel();
        self.dialogs
            .send(Request::SwfCall(
                path.to_owned(),
                function.to_owned(),
                args.to_vec(),
                tx,
            ))
            .ok()?;
        rx.recv().ok().flatten()
    }
    fn swf_panel_focus(&mut self, path: &str) {
        let _ = self.dialogs.send(Request::SwfFocus(path.to_owned()));
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Job {
    /// Starts `script` on `input` on a thread of its own (with a large stack: Boa needs
    /// it for big scripts).
    pub fn start(name: String, script: String, input: crate::session::JsflInput) -> Self {
        let (tx, rx) = mpsc::channel();
        let (done, outcomes) = mpsc::channel();
        let (fire, fired) = mpsc::channel::<Fire>();
        std::thread::Builder::new()
            .name("jsfl".into())
            .stack_size(64 << 20)
            .spawn(move || {
                let host = ChannelHost {
                    files: ide_jsfl::LocalFiles,
                    script_uri: input.script_uri.clone(),
                    dialogs: tx,
                };
                let mut engine = ide_jsfl::Engine::new(
                    Box::new(host),
                    input.fonts,
                    input.documents,
                    input.toolbar,
                );
                if let Some(start) = input.start {
                    engine.start_at(start);
                }
                let r = engine.eval_string(&script);
                let mut out = engine.outcome();
                match r {
                    Ok(v) => out.result = Some(v),
                    Err(e) => out.error = Some(e),
                }
                let id = engine.id();
                if done.send((out, id)).is_err() {
                    return;
                }
                // Its listeners outlive it, as in legacy 5.5: until none is left, or the app lets
                // go of it.
                while ide_jsfl::events::listens(id, None) {
                    let Ok(f) = fired.recv() else { return };
                    engine.follow(f.documents, f.start, f.toolbar, f.pen);
                    for e in f.events {
                        engine.fire(e);
                    }
                    if done.send((engine.heard(), id)).is_err() {
                        return;
                    }
                }
            })
            .expect("start the JSFL thread");
        Self {
            name,
            dialogs: rx,
            outcomes,
            done: None,
            fire,
            engine: 0,
            event: false,
            pending: Vec::new(),
            toolbar: None,
            synced: None,
            current: None,
            browse: None,
            test_movie: None,
            swf_calls: Vec::new(),
            swf_focus: Vec::new(),
            docs: Vec::new(),
        }
    }

    /// The next dialog to show, if the script is waiting on one.
    pub fn poll(&mut self) {
        if self.current.is_none()
            && self.browse.is_none()
            && let Ok(r) = self.dialogs.try_recv()
        {
            match r {
                Request::Dialog(d, reply) => self.current = Some(DialogUi::new(d, reply)),
                Request::Browse(b, reply) => self.browse = Some((b, reply)),
                Request::TestMovie(n, swf, size) => self.test_movie = Some((n, swf, size)),
                Request::SwfCall(p, f, a, reply) => self.swf_calls.push((p, f, a, reply)),
                Request::SwfFocus(p) => self.swf_focus.push(p),
            }
        }
    }

    /// Tells its listeners of `f`; they may have ended already (50 ms are waited), as they have in
    /// legacy 5.5 before anything else happens.
    pub fn tell(&mut self, f: Fire) {
        self.event = true;
        if self.fire.send(f).is_ok() {
            self.done = (self.outcomes)
                .recv_timeout(std::time::Duration::from_millis(50))
                .ok();
        }
    }

    pub fn finished(&mut self) -> bool {
        if self.done.is_none() {
            self.done = match self.outcomes.try_recv() {
                Ok(d) => Some(d),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some((
                    ide_jsfl::Outcome {
                        error: Some("the script's thread failed".into()),
                        ..Default::default()
                    },
                    0,
                )),
            };
        }
        self.current.is_none() && self.browse.is_none() && self.done.is_some()
    }

    /// What it did, once it has finished.
    pub fn take(&mut self) -> ide_jsfl::Outcome {
        let (out, engine) = self.done.take().unwrap_or_default();
        self.engine = engine;
        out
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// A script on its own thread shows a dialog; the app's side answers (a button whose
    /// handler changes the dialog, then OK with an edited value); the script gets the
    /// values. The dialog draws without panicking.
    #[test]
    fn browse_through_a_job() {
        let script = r#"
            fl.trace(fl.browseForFileURL("save", "Save Title"));
            fl.trace(fl.browseForFolderURL("Pick one"));
        "#;
        let input = crate::session::JsflInput {
            documents: Vec::new(),
            fonts: None,
            toolbar: Default::default(),
            start: None,
            script_uri: None,
        };
        let mut job = Job::start("t".into(), script.into(), input);
        let take = |job: &mut Job| {
            for _ in 0..500 {
                job.poll();
                if let Some(b) = job.browse.take() {
                    return b;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("no browse request");
        };
        // The app's dialog for each request draws (the folder one with its description).
        let ctx = egui::Context::default();
        let mut recents = crate::file_dialog::Recents::default();
        let dir = std::env::temp_dir();
        let (b, reply) = take(&mut job);
        assert_eq!(
            (b.kind, b.title.as_str()),
            (ide_jsfl::files::BrowseKind::Save, "Save Title")
        );
        let mut d = crate::file_dialog::OpenDialog {
            save: Some("untitled".into()),
            browse: Some(b),
            ..crate::file_dialog::OpenDialog::at(dir.clone())
        };
        assert_eq!(d.title(), "Save Title");
        let mut out = ctx.run_ui(Default::default(), |ui| {
            d.show(ui.ctx(), &mut recents, None);
        });
        out.textures_delta.clear();
        reply.send(Some("/tmp/a b/New File.txt".into())).unwrap();
        let (b, reply) = take(&mut job);
        let mut d = crate::file_dialog::OpenDialog {
            browse: Some(b),
            ..crate::file_dialog::OpenDialog::at(dir)
        };
        assert_eq!(d.title(), "Choose a Folder");
        // With New Folder's name row showing too.
        d.new_folder = Some("untitled folder".into());
        let mut out = ctx.run_ui(Default::default(), |ui| {
            d.show(ui.ctx(), &mut recents, None);
        });
        out.textures_delta.clear();
        reply.send(None).unwrap();
        for _ in 0..500 {
            if job.finished() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        while !job.finished() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let out = job.take();
        assert_eq!(out.error, None);
        assert_eq!(
            out.output.lines().collect::<Vec<_>>(),
            ["file:///tmp/a%20b/New%20File.txt", "null"]
        );
    }

    #[test]
    fn dialog_through_a_job() {
        let script = r##"
            var r = fl.xmlPanelFromString('<dialog title="T" buttons="accept, cancel">' +
              '<textbox id="name" value="a"/><checkbox id="c" label="C"/>' +
              '<menulist id="m"><menupop><menuitem label="One" value="1"/></menupop></menulist>' +
              '<button id="b" label="B" oncommand="fl.xmlui.set(&quot;name&quot;, &quot;from handler&quot;)"/>' +
              '<radiogroup id="r"><radio label="X" value="x"/></radiogroup><colorchip id="k" color="#336699"/>' +
              '<popupslider id="s" value="3" minvalue="0" maxvalue="10"/><listbox id="l"><listitem label="L"/></listbox>' +
              '<flash src="x.swf"/></dialog>');
            fl.trace(r.dismiss + " " + r.name + " " + r.c);
        "##;
        let input = crate::session::JsflInput {
            documents: Vec::new(),
            fonts: None,
            toolbar: Default::default(),
            start: None,
            script_uri: None,
        };
        let mut job = Job::start("t".into(), script.into(), input);
        let ctx = egui::Context::default();
        let wait = |job: &mut Job| {
            for _ in 0..500 {
                job.poll();
                if job.current.is_some() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("no dialog");
        };
        let draw = |d: &mut DialogUi| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                show(ui.ctx(), d);
            });
            out.textures_delta.clear();
        };
        wait(&mut job);
        let mut d = job.current.take().unwrap();
        draw(&mut d);
        assert_eq!(d.dialog.title, "T");
        let values = d.dialog.values.clone();
        d.answer(Event::Command("b".into(), values));
        wait(&mut job);
        let mut d = job.current.take().unwrap();
        draw(&mut d);
        assert_eq!(d.dialog.values["name"], "from handler");
        let mut values = d.dialog.values.clone();
        values.insert("c".into(), "true".into());
        d.answer(Event::Accept(values));
        for _ in 0..500 {
            if job.finished() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        while !job.finished() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let out = job.take();
        assert_eq!(out.error, None);
        assert_eq!(out.output, "accept from handler true\n");
    }
}
