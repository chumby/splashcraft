//! Window SWF panels, as legacy 5.5 authoring runs them: the SWFs in the settings folder's
//! `WindowSWF` (legacy 5.5's `Configuration/WindowSWF`), listed under Window ▸ Other Panels by
//! their `names.xml` names, each playing in the embedded player (Ruffle) in a dock panel of its
//! own.
//!
//! A panel talks to the IDE as in legacy 5.5: `adobe.utils.MMExecute(script)` runs JSFL on the
//! document being edited and returns the script's value as a string (`String(value)`), and its
//! `ExternalInterface.addCallback` functions answer JSFL's `swfPanel.call` (see
//! `ide_jsfl::swf_panel` for the JSFL side).
//!
//! While a panel runs, the app's session is handed to it (`Panels::run`): its `MMExecute` scripts
//! edit that document, each call a History step, their traces kept for the Output panel. A panel's
//! callback reached from its own `MMExecute` (a script calling back into the panel) answers
//! nothing, as does a call to a panel that isn't open. Legacy 5.5 lists a panel in `fl.swfPanels`
//! once it has been opened; SplashCraft lists every one in the folder.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui_wgpu::RenderState;
use ide_player::{RufflePlayer, TestPlayer};

use crate::session::Session;
use crate::test_movie::PlayerView;

/// The settings folder as JSFL names it (`fl.configURI`): a `file:///` URI ending in "/".
pub fn config_uri() -> Option<String> {
    let d = crate::spelling::config_dir()?;
    let p = d.to_string_lossy().replace('\\', "/").replace(' ', "%20");
    Some(format!(
        "file://{}{}/",
        if p.starts_with('/') { "" } else { "/" },
        p
    ))
}

/// The panels in the settings folder's `WindowSWF`, in `fl.swfPanels` order.
pub fn available() -> Vec<ide_jsfl::swf_panel::Panel> {
    let Some(config) = config_uri() else {
        return Vec::new();
    };
    let mut host = ide_jsfl::default_host();
    ide_jsfl::swf_panel::panels(host.as_mut(), &config)
}

/// JSFL run for a panel (`MMExecute`): local files and the settings folder.
struct PanelHost {
    files: Box<dyn ide_jsfl::Host>,
}

impl ide_jsfl::Host for PanelHost {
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
    fn config_uri(&mut self) -> Option<String> {
        config_uri()
    }
}

/// Where a panel's `MMExecute` finds the document: the session, handed over while panels
/// run, and the traces its scripts made.
#[derive(Default)]
pub struct Bridge {
    pub session: Option<Session>,
    pub output: String,
}

/// Runs `script` for a panel: on the bridged session's document (its changes History
/// steps), or with no document. Returns the script's value as a string; an error is traced.
pub fn mm_execute(bridge: &RefCell<Bridge>, script: &str) -> String {
    let Ok(mut b) = bridge.try_borrow_mut() else {
        return String::new();
    };
    let host = Box::new(PanelHost {
        files: ide_jsfl::default_host(),
    });
    let (out, applied) = match b.session.as_mut() {
        Some(s) => {
            let input = s.jsfl_input();
            let out = ide_jsfl::run_at(
                script,
                host,
                input.fonts,
                input.documents,
                input.toolbar,
                input.start,
            );
            let result = out.result.clone();
            let r = s.apply_jsfl(out);
            (result, r)
        }
        None => {
            let out = ide_jsfl::run_at(
                script,
                host,
                None,
                Vec::new(),
                ide_jsfl::edit::Toolbar::default(),
                None,
            );
            let r = match &out.error {
                None => Ok(out.output.clone()),
                Some(e) => Err(format!("{}{e}", out.output)),
            };
            (out.result, r)
        }
    };
    match applied {
        Ok(t) => b.output.push_str(&t),
        Err(e) => {
            b.output.push_str(&e);
            if !e.ends_with('\n') {
                b.output.push('\n');
            }
        }
    }
    out.unwrap_or_default()
}

/// An open panel.
pub struct Panel {
    /// Its file name without ".swf" (the pane's key).
    pub file: String,
    /// Its localized name.
    pub name: String,
    pub path: PathBuf,
    view: Option<PlayerView<RufflePlayer>>,
    /// Why it couldn't start, shown in its place.
    error: Option<String>,
}

/// The open panels and the bridge their scripts use.
#[derive(Default)]
pub struct Panels {
    pub open: Vec<Panel>,
    pub bridge: Rc<RefCell<Bridge>>,
}

impl std::fmt::Debug for Panels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Panels")
            .field(
                "open",
                &self.open.iter().map(|p| &p.file).collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl Panels {
    /// The panel for `file`, opened (not yet started) if it wasn't.
    pub fn open(&mut self, file: &str) -> Option<&mut Panel> {
        if !self.open.iter().any(|p| p.file == file) {
            let p = available().into_iter().find(|p| p.file == file)?;
            self.open.push(Panel {
                file: p.file,
                name: p.name,
                path: PathBuf::from(p.path),
                view: None,
                error: None,
            });
        }
        self.open.iter_mut().find(|p| p.file == file)
    }

    /// A panel's name for its tab (its localized name, else the file name).
    pub fn title(&self, file: &str) -> String {
        self.open
            .iter()
            .find(|p| p.file == file)
            .map(|p| p.name.clone())
            .or_else(|| {
                available()
                    .into_iter()
                    .find(|p| p.file == file)
                    .map(|p| p.name)
            })
            .unwrap_or_else(|| file.to_owned())
    }

    /// Shows panel `file` filling `ui`, starting it the first time, with `session` handed
    /// to its scripts meanwhile. Returns the traces its scripts made.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        rs: &RenderState,
        file: &str,
        session: &mut Option<Session>,
    ) -> String {
        let bridge = self.bridge.clone();
        let Some(p) = self.open(file) else {
            ui.weak(format!(
                "{file}: no such panel in the settings folder's WindowSWF."
            ));
            return String::new();
        };
        if p.view.is_none() && p.error.is_none() {
            let started = std::fs::read(&p.path)
                .map_err(|e| e.to_string())
                .and_then(|swf| {
                    let b = bridge.clone();
                    let mm: ide_player::MmExecute = Rc::new(move |s: &str| mm_execute(&b, s));
                    let ppp = ui.ctx().pixels_per_point();
                    let size = ui.available_size().max(egui::vec2(32.0, 32.0)) * ppp;
                    RufflePlayer::new_panel(
                        &crate::test_movie::gpu(rs),
                        &swf,
                        &format!("{}.swf", p.file),
                        p.path.parent(),
                        None,
                        (size.x as u32, size.y as u32),
                        f64::from(ppp),
                        mm,
                    )
                });
            match started {
                Ok(player) => p.view = Some(PlayerView::new(player)),
                Err(e) => p.error = Some(e),
            }
        }
        if let Some(e) = &p.error {
            ui.colored_label(
                crate::theme::Palette::current().error,
                format!("{}: {e}", p.name),
            );
            return String::new();
        }
        let Some(view) = &mut p.view else {
            return String::new();
        };
        // The session is the panel's while it runs (its MMExecute edits the document).
        bridge.borrow_mut().session = session.take();
        view.show(ui, rs, true);
        let traces = view.player.take_output();
        let next = view.player.time_to_next_tick();
        let mut b = bridge.borrow_mut();
        *session = b.session.take();
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(next.min(1.0)));
        traces + &std::mem::take(&mut b.output)
    }

    /// JSFL's `swfPanel.call` (from a script on its own thread) for the panel at `path`: its callback `function` with `args`,
    /// with `session` handed to the panel's scripts meanwhile.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn call(
        &mut self,
        path: &str,
        function: &str,
        args: &[serde_json::Value],
        session: &mut Option<Session>,
    ) -> (Option<serde_json::Value>, String) {
        let bridge = self.bridge.clone();
        let Some(view) = self
            .open
            .iter_mut()
            .find(|p| p.path.to_string_lossy() == path)
            .and_then(|p| p.view.as_mut())
        else {
            return (None, String::new());
        };
        bridge.borrow_mut().session = session.take();
        let r = view.player.call(function, args);
        let mut b = bridge.borrow_mut();
        *session = b.session.take();
        (r, std::mem::take(&mut b.output))
    }

    /// Closes panel `file` (its player stops).
    pub fn close(&mut self, file: &str, rs: Option<&RenderState>) {
        if let Some(i) = self.open.iter().position(|p| p.file == file) {
            let mut p = self.open.remove(i);
            if let (Some(v), Some(rs)) = (&mut p.view, rs) {
                v.close(rs);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel's MMExecute edits the session's document (a History step) and returns the
    /// script's value; its traces are kept for the Output panel.
    #[test]
    fn mm_execute_runs_on_the_session() {
        let bridge = RefCell::new(Bridge {
            session: Some(Session::new(
                "t".into(),
                ide_model::Document::new_blank("t"),
                None,
            )),
            output: String::new(),
        });
        let r = mm_execute(
            &bridge,
            "fl.trace('hi'); fl.getDocumentDOM().addNewRectangle({left: 0, top: 0, right: 10, \
             bottom: 10}, 0); fl.getDocumentDOM().name",
        );
        assert_eq!(r, "t");
        let b = bridge.borrow();
        assert_eq!(b.output, "hi\n");
        let s = b.session.as_ref().unwrap();
        assert_eq!(s.history.done().len(), 1);
        drop(b);
        // No document: still runs.
        let empty = RefCell::new(Bridge::default());
        assert_eq!(mm_execute(&empty, "fl.getDocumentDOM()"), "null");
        // A script error is traced; the value is empty.
        assert_eq!(mm_execute(&empty, "nope()"), "");
        assert!(empty.borrow().output.contains("nope"));
    }
}
