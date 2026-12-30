//! File ▸ Import ▸ Import WebAssembly…: a `.wasm` module (C, C++, Rust…) as an ActionScript 3.0
//! class (`ide_wasm`): the class's name, the SWC to write, what the class has and code to start
//! from. The SWC goes beside the document and onto its library path; publishing converts the
//! module again when it has changed.

use std::path::{Path, PathBuf};

use crate::App;
use crate::modal::{DialogButton as _, ShowModal as _};
use ide_command::publish_settings as ps;
use ide_command::source_path;

#[cfg(target_arch = "wasm32")]
pub const NOT_IN_BROWSER: &str = "WebAssembly modules can't be imported in the browser.";

/// The dialog.
#[derive(Debug)]
pub struct WasmImport {
    /// The module.
    path: PathBuf,
    bytes: Vec<u8>,
    class: String,
    /// The SWC, from the folder `dir`; follows the class's name until it is typed in.
    swc: String,
    typed: bool,
    dir: PathBuf,
    /// The module as the class `of`, or why not.
    of: String,
    made: Result<ide_wasm::Converted, String>,
    example: String,
    /// Why importing failed.
    error: Option<String>,
}

/// What a document has to have for the class to work, if it hasn't.
fn trouble(doc: &ide_model::Document) -> Option<&'static str> {
    let s = ide_publish::Settings::of(doc);
    if s.as_version < 3 {
        Some(
            "This document uses ActionScript 2.0. The class needs ActionScript 3.0: see File ▸ ActionScript Settings.",
        )
    } else if s.version < 11 {
        Some("The class needs SWF Player 10.2 or later: see File ▸ Publish Settings.")
    } else {
        None
    }
}

impl WasmImport {
    /// For the module at `path`, imported into a document in the folder `doc_dir` (`None`: not
    /// saved yet; the SWC goes beside the module).
    pub fn new(path: &Path, bytes: Vec<u8>, doc_dir: Option<&Path>) -> WasmImport {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let dir = doc_dir.or(path.parent()).unwrap_or(Path::new(""));
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut w = WasmImport {
            class: ide_wasm::class_name(&stem),
            swc: String::new(),
            typed: false,
            dir: dir.to_path_buf(),
            path,
            bytes,
            of: String::new(),
            made: Err(String::new()),
            example: String::new(),
            error: None,
        };
        w.convert();
        w
    }

    /// Converts the module as the class named now.
    fn convert(&mut self) {
        if self.of == self.class {
            return;
        }
        self.of.clone_from(&self.class);
        self.error = None;
        self.made = ide_wasm::convert(&self.bytes, &self.class).map_err(|e| e.to_string());
        if let Ok(c) = &self.made {
            self.example = ide_wasm::example(&self.class, c);
            if !self.typed {
                let name = self.class.rsplit('.').next().unwrap_or(&self.class);
                self.swc = format!("{name}.swc");
            }
        }
    }

    /// Writes the SWC; its file.
    fn write(&self) -> Result<PathBuf, String> {
        let made = self.made.as_ref().map_err(Clone::clone)?;
        let mut name = self.swc.trim().to_owned();
        if name.is_empty() {
            return Err("Give the SWC a file name.".into());
        }
        if !name.to_ascii_lowercase().ends_with(".swc") {
            name.push_str(".swc");
        }
        let to = self.dir.join(name);
        if let Ok(old) = std::fs::read(&to)
            && ide_wasm::source_of(&old).is_none()
        {
            return Err(format!(
                "{} exists, and isn't from a WebAssembly module. Choose another name.",
                to.display()
            ));
        }
        let folder = to.parent().unwrap_or(Path::new(""));
        let from = source_path::relative(&self.path.to_string_lossy(), &folder.to_string_lossy());
        let swc = made.swc_from(&self.bytes, &self.class, &from);
        crate::write_file(&to, swc).map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(to)
    }

    /// The dialog's window; `Some(true)` to import, `Some(false)` to give up.
    fn show(&mut self, ctx: &egui::Context, trouble: Option<&str>) -> Option<bool> {
        let mut out = None;
        let mut open = true;
        egui::Window::new("Import WebAssembly")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.set_width(520.0);
                egui::Grid::new("wasm import")
                    .num_columns(2)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Module:");
                        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
                        ui.label(name)
                            .on_hover_text(self.path.display().to_string());
                        ui.end_row();
                        ui.label("Class:");
                        ui.add(egui::TextEdit::singleline(&mut self.class).desired_width(400.0))
                            .on_hover_text("With its package, if it is to be in one: my.libs.Crc");
                        ui.end_row();
                        ui.label("SWC file:");
                        let r =
                            ui.add(egui::TextEdit::singleline(&mut self.swc).desired_width(400.0));
                        self.typed |= r.changed();
                        if r.changed() {
                            self.error = None;
                        }
                        r.on_hover_text(format!("In {}", self.dir.display()));
                        ui.end_row();
                    });
                self.convert();
                ui.add_space(8.0);
                let red = crate::theme::Palette::current().error;
                match &self.made {
                    Err(e) => {
                        ui.colored_label(red, e);
                    }
                    Ok(c) => {
                        ui.horizontal(|ui| {
                            ui.label("To start from, in a frame script:");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Copy").clicked() {
                                        ui.ctx().copy_text(self.example.clone());
                                    }
                                },
                            );
                        });
                        egui::ScrollArea::vertical()
                            .id_salt("wasm example")
                            .max_height(220.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.example.as_str())
                                        .code_editor()
                                        .desired_rows(4)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        if !c.imports.is_empty() {
                            ui.label(format!(
                                "The module calls {} of the movie's functions, given as above.",
                                c.imports.len()
                            ));
                        }
                    }
                }
                for t in trouble.into_iter().chain(self.error.as_deref()) {
                    ui.add_space(4.0);
                    ui.colored_label(red, t);
                }
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ok = ui.add_enabled(self.made.is_ok(), egui::Button::new("Import"));
                    if ok.ok_clicked() {
                        out = Some(true);
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        out = Some(false);
                    }
                });
            });
        if open { out } else { Some(false) }
    }
}

impl App {
    /// Opens the dialog on a module's file.
    pub(crate) fn open_wasm_import(&mut self, source: &str, bytes: &[u8]) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (source, bytes);
            self.status = NOT_IN_BROWSER.into();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(s) = &self.session else { return };
            let dir = s.file.as_deref().and_then(Path::parent);
            let dir = dir.map(|d| std::path::absolute(d).unwrap_or_else(|_| d.to_path_buf()));
            self.wasm_import = Some(WasmImport::new(
                Path::new(source),
                bytes.to_vec(),
                dir.as_deref(),
            ));
        }
    }

    pub(crate) fn wasm_import_dialog(&mut self, ctx: &egui::Context) {
        let (Some(w), Some(s)) = (&mut self.wasm_import, &self.session) else {
            self.wasm_import = None;
            return;
        };
        match w.show(ctx, trouble(&s.doc)) {
            None => {}
            Some(false) => self.wasm_import = None,
            Some(true) => match self.finish_wasm_import() {
                Ok(done) => {
                    self.status = done;
                    self.wasm_import = None;
                }
                Err(e) => {
                    if let Some(w) = &mut self.wasm_import {
                        w.error = Some(e);
                    }
                }
            },
        }
    }

    /// The SWC written and put on the document's library path.
    fn finish_wasm_import(&mut self) -> Result<String, String> {
        let (Some(w), Some(s)) = (&self.wasm_import, &mut self.session) else {
            return Err("No document.".into());
        };
        let swc = w.write()?;
        let full = swc.to_string_lossy().into_owned();
        let entry = match s.file.as_deref().and_then(Path::parent) {
            Some(d) => {
                let d = std::path::absolute(d).unwrap_or_else(|_| d.to_path_buf());
                source_path::relative(&full, &d.to_string_lossy())
            }
            None => full,
        };
        let stem = Path::new(&s.name).file_stem().unwrap_or_default();
        let mut x = (s.doc.publish_settings.clone())
            .unwrap_or_else(|| ps::new_document(&stem.to_string_lossy()));
        ps::add_library_path(&mut x, &entry);
        s.set_publish_settings(x);
        Ok(format!(
            "Imported {} as the class {}: {entry} is on the library path",
            w.path.file_name().unwrap_or_default().to_string_lossy(),
            w.class
        ))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    const MODULE: &[u8] = include_bytes!("../../ide-wasm/tests/data/clib.wasm");
    const OTHER: &[u8] = include_bytes!("../../ide-wasm/tests/data/library.wasm");

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wasm-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("c")).unwrap();
        d
    }

    /// The SWC is named for the class, knows its module, and doesn't replace another file.
    #[test]
    fn writes_the_swc() {
        let d = folder("write");
        let module = d.join("c/my-lib.wasm");
        std::fs::write(&module, MODULE).unwrap();
        let mut w = WasmImport::new(&module, MODULE.to_vec(), Some(&d));
        assert_eq!((w.class.as_str(), w.swc.as_str()), ("My_lib", "My_lib.swc"));
        w.class = "libs.Crc".into();
        w.convert();
        assert_eq!(w.swc, "Crc.swc");
        assert!(w.example.contains("import libs.Crc;"), "{}", w.example);
        std::fs::write(d.join("Crc.swc"), "someone's").unwrap();
        assert!(w.write().unwrap_err().contains("another name"));
        w.swc = "Mine".into();
        let to = w.write().unwrap();
        assert_eq!(to, d.join("Mine.swc"));
        let source = ide_wasm::source_of(&std::fs::read(&to).unwrap()).unwrap();
        assert_eq!(source.path, "./c/my-lib.wasm");
        assert_eq!(source.class, "libs.Crc");
        // Its own SWC is replaced.
        w.write().unwrap();
        w.class = "1".into();
        w.convert();
        assert!(w.write().is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Imported into a document, a movie uses the class; a module built again is used as it
    /// is now.
    #[test]
    fn publishes() {
        let d = folder("publish");
        let module = d.join("c/lib.wasm");
        std::fs::write(&module, MODULE).unwrap();
        let mut w = WasmImport::new(&module, MODULE.to_vec(), Some(&d));
        w.class = "Lib".into();
        w.convert();
        w.write().unwrap();
        let mut doc = ide_model::Document::new_document(
            "a.fla",
            &ide_model::document::NewDocument::of(ide_model::document::DocKind::ActionScript3),
        );
        assert_eq!(trouble(&doc), None);
        let mut x = (doc.publish_settings.clone()).unwrap_or_else(|| ps::new_document("a"));
        let before = ps::library_paths(&x, false);
        ps::add_library_path(&mut x, "./Lib.swc");
        ps::add_library_path(&mut x, "./Lib.swc");
        let mut after = before.clone();
        after.push("./Lib.swc".into());
        assert_eq!(ps::library_paths(&x, false), after);
        doc.publish_settings = Some(x);
        // A document whose frame has the script, published: the messages.
        let publish = |code: &str| {
            let mut x = doc.save();
            let dom = x.files.get_mut("DOMDocument.xml").unwrap();
            let text = String::from_utf8(dom.to_vec()).unwrap();
            let (before, rest) = text.split_once("<layers>").unwrap();
            let (_, after) = rest.split_once("</layers>").unwrap();
            *dom = format!(
                "{before}<layers><DOMLayer name=\"a\"><frames><DOMFrame index=\"0\" \
                 keyMode=\"9728\"><Actionscript><script><![CDATA[{code}]]></script></Actionscript>\
                 <elements/></DOMFrame></frames></DOMLayer></layers>{after}"
            )
            .into_bytes()
            .into();
            let opts = ide_publish::Options {
                fla_dir: Some(d.clone()),
                ..Default::default()
            };
            let doc = std::sync::Arc::new(ide_model::Document::load(&x).unwrap());
            let p = ide_publish::publish(doc, &opts);
            p.messages
                .iter()
                .map(|m| m.text.clone())
                .collect::<Vec<_>>()
        };
        let old = "var l:Lib = new Lib(); trace(l.crc32(l.buffer(), 3));";
        let new = "var l:Lib = new Lib(); trace(l.hello(l.alloc(9)), l.wasi.list());";
        assert_eq!(publish(old), Vec::<String>::new());
        assert!(!publish(new).is_empty());
        std::fs::write(&module, OTHER).unwrap();
        assert_eq!(publish(new), Vec::<String>::new());
        std::fs::write(&module, "not a module").unwrap();
        let bad = publish(new);
        assert!(
            bad.iter().any(|m| m.contains("can't be converted again")),
            "{bad:?}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
