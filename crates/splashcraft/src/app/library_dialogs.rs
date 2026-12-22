//! The Library's dialogs: symbols, their linkage and classes, sounds, bitmaps, updating.

use crate::*;

/// The Convert to Symbol dialog's values.
#[derive(Debug, Clone)]
pub(crate) struct ConvertDialog {
    pub(crate) name: String,
    pub(crate) kind: ide_command::symbol::Kind,
    pub(crate) reg: ide_command::symbol::Registration,
    /// Insert ▸ New Symbol (an empty symbol, no registration) rather than Convert.
    pub(crate) new_symbol: bool,
    /// Library ▸ Duplicate…: the symbol copied (no registration either).
    pub(crate) duplicate: Option<String>,
    /// Folder: where the symbol goes (Library root each time the dialog opens).
    pub(crate) folder: session::SymbolFolder,
    /// Advanced: Enable guides for 9-slice scaling, and the linkage.
    pub(crate) scale9: bool,
    pub(crate) linkage: ide_command::library::ConvertLinkage,
    /// The document publishes ActionScript 3.0 (Class and Base Class; else Identifier).
    pub(crate) as3: bool,
    /// Move to folder… while it is open.
    pub(crate) move_to: Option<MoveToFolder>,
    /// The "no definition for this class" warning while it is open, and its "Don't show
    /// again." box.
    pub(crate) warn_class: bool,
    pub(crate) warn_dont: bool,
}

impl ConvertDialog {
    pub(crate) fn new(
        s: &Session,
        kind: ide_command::symbol::Kind,
        reg: ide_command::symbol::Registration,
        new_symbol: bool,
    ) -> Self {
        Self {
            name: ide_command::symbol::next_name(&s.doc),
            kind,
            reg,
            new_symbol,
            duplicate: None,
            folder: session::SymbolFolder::Root,
            scale9: false,
            linkage: Default::default(),
            as3: extlib::as_version(&s.doc) >= 3,
            move_to: None,
            warn_class: false,
            warn_dont: false,
        }
    }

    /// Duplicate Symbol on `symbol`: "X copy" in its own folder.
    pub(crate) fn duplicate(s: &Session, symbol: &str) -> Option<Self> {
        use ide_command::library as L;
        let kind = L::symbol_item(&s.doc, symbol)?.symbol_type.clone();
        let copy = L::copy_name(&s.doc, symbol);
        let (folder, name) = match copy.rsplit_once('/') {
            Some((f, n)) => (session::SymbolFolder::Existing(f.to_owned()), n.to_owned()),
            None => (session::SymbolFolder::Root, copy),
        };
        Some(Self {
            name,
            folder,
            scale9: L::scale_grid(&s.doc, symbol).is_some(),
            duplicate: Some(symbol.to_owned()),
            ..Self::new(
                s,
                ide_command::symbol::Kind::of(kind.as_deref().unwrap_or("")),
                ide_command::symbol::Registration { col: 1, row: 1 },
                true,
            )
        })
    }
}

/// Convert to Symbol's Move to folder… dialog.
#[derive(Debug, Clone)]
pub(crate) struct MoveToFolder {
    /// 0 Library root, 1 New folder, 2 Existing folder (legacy 5.5 keeps the last choice).
    pub(crate) choice: u8,
    pub(crate) new_name: String,
    pub(crate) existing: Option<String>,
}

impl MoveToFolder {
    /// The dialog opened on `choice` in a library with `folders`.
    pub(crate) fn new(choice: u8, folders: &[String]) -> Self {
        Self {
            choice,
            new_name: (1..)
                .map(|k| format!("untitled folder {k}"))
                .find(|n| !folders.contains(n))
                .unwrap_or_default(),
            existing: None,
        }
    }

    /// The dialog: `Some(true)` for Select, `Some(false)` for Cancel.
    pub(crate) fn show(&mut self, ctx: &egui::Context, folders: &[String]) -> Option<bool> {
        let (mut select, mut back) = (false, false);
        egui::Window::new("Move to folder...")
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .order(egui::Order::Foreground)
            .show_modal(ctx, |ui| {
                ui.radio_value(&mut self.choice, 0, "Library root");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.choice, 1, "New folder:");
                    ui.add_enabled(
                        self.choice == 1,
                        egui::TextEdit::singleline(&mut self.new_name),
                    );
                });
                ui.radio_value(&mut self.choice, 2, "Existing folder:");
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(240.0, 160.0));
                    egui::ScrollArea::vertical()
                        .max_height(200.0)
                        .show(ui, |ui| {
                            for f in folders {
                                let depth = f.matches('/').count();
                                let leaf = f.rsplit('/').next().unwrap_or(f);
                                ui.horizontal(|ui| {
                                    ui.add_space(depth as f32 * 14.0);
                                    let on =
                                        self.choice == 2 && self.existing.as_deref() == Some(f);
                                    let r = ui.add_enabled(
                                        self.choice == 2,
                                        egui::Button::selectable(on, format!("🗀 {leaf}")),
                                    );
                                    if r.clicked() {
                                        self.existing = Some(f.clone());
                                    }
                                    if r.double_clicked() {
                                        select = true;
                                    }
                                });
                            }
                        });
                });
                ui.horizontal(|ui| {
                    let can = match self.choice {
                        1 => !self.new_name.trim().is_empty(),
                        2 => self.existing.is_some(),
                        _ => true,
                    };
                    select |= ui
                        .add_enabled(can, egui::Button::new("Select"))
                        .ok_clicked();
                    back = ui.button("Cancel").cancel_clicked();
                });
            });
        (select || back).then_some(select)
    }

    /// The folder chosen.
    pub(crate) fn folder(&self) -> session::SymbolFolder {
        match self.choice {
            1 => session::SymbolFolder::New(self.new_name.trim().to_owned()),
            2 => session::SymbolFolder::Existing(self.existing.clone().unwrap_or_default()),
            _ => session::SymbolFolder::Root,
        }
    }
}

/// The library's folders (full names), in library order.
pub(crate) fn library_folders(doc: &ide_model::Document) -> Vec<String> {
    let mut v: Vec<String> = doc
        .dom
        .folders
        .iter()
        .flat_map(|l| l.iter())
        .filter_map(|f| f.name.clone())
        .collect();
    v.sort_by(|a, b| ide_command::symbol::natural_cmp(a, b));
    v
}

/// Convert to Symbol's Advanced section, enabled as legacy 5.5 enables it: Import for runtime
/// sharing excludes Export for ActionScript (and its first-frame, base class and export-for-sharing
/// settings); ticking Export for ActionScript fills in the class (AS3: the name without spaces,
/// with the type's base class) or the identifier (AS2: the name).
pub(crate) fn convert_advanced_ui(
    ui: &mut egui::Ui,
    d: &mut ConvertDialog,
    short: &dyn Fn(&str) -> String,
) -> Option<ClassButton> {
    ui.checkbox(&mut d.scale9, "Enable guides for 9-slice scaling");
    let clicked = linkage_groups(
        ui,
        &mut d.linkage,
        &LinkageFor::symbol(d.kind, &d.name, short),
        d.as3,
    );
    // Authortime sharing needs the symbol to exist: greyed here, as in legacy 5.5 (Symbol
    // Properties sets a source).
    ui.add_enabled_ui(false, |ui| {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label("Authortime Sharing");
            let _ = ui.button("Share with Project");
            ui.horizontal(|ui| {
                let _ = ui.button("Source File...");
                ui.label("File:");
            });
            ui.horizontal(|ui| {
                let _ = ui.button("Symbol...");
                ui.label("Symbol name:");
            });
            let mut no = false;
            ui.checkbox(&mut no, "Update automatically");
        });
    });
    clicked
}

/// Class or Base Class with its ✓ and ✎ buttons (`on`: the field and buttons enabled).
pub(crate) fn class_row(
    ui: &mut egui::Ui,
    value: &mut String,
    on: bool,
    base: bool,
    clicked: &mut Option<ClassButton>,
) {
    ui.horizontal(|ui| {
        ui.add_enabled(on, egui::TextEdit::singleline(value));
        if ui
            .add_enabled(on, egui::Button::new("✓").small())
            .on_hover_text("Validate class definition")
            .clicked()
        {
            *clicked = Some(ClassButton::Check(base));
        }
        if ui
            .add_enabled(on, egui::Button::new("✏").small())
            .on_hover_text("Edit class definition")
            .clicked()
        {
            *clicked = Some(ClassButton::Edit(base));
        }
    });
}

/// What the ActionScript Linkage and Runtime Shared Library groups fill in and allow for
/// one kind of library item.
pub(crate) struct LinkageFor {
    /// The class Export for ActionScript (or Import) fills in (AS3), and the identifier (AS2).
    pub class: String,
    pub identifier: String,
    /// The base class it fills in (AS3).
    pub base: &'static str,
    /// Whether it can be exported at all (a graphic can't).
    pub exportable: bool,
    /// Whether an ActionScript 2.0 document gives it a class too (symbols: yes; sounds: no).
    pub as2_class: bool,
    /// Whether unticking Export for ActionScript empties Class and Base Class (sounds).
    pub clear_off: bool,
}

impl LinkageFor {
    /// A symbol of `kind` named `name`: its class the name as `short` makes it, its identifier the
    /// name.
    pub fn symbol(
        kind: ide_command::symbol::Kind,
        name: &str,
        short: &dyn Fn(&str) -> String,
    ) -> LinkageFor {
        LinkageFor {
            class: short(name),
            identifier: name.trim().to_owned(),
            base: ide_command::library::default_base_class(kind),
            exportable: kind != ide_command::symbol::Kind::Graphic,
            as2_class: true,
            clear_off: false,
        }
    }

    /// A sound item (its short name): class and identifier its name as it is, base class
    /// flash.media.Sound.
    pub fn sound(short: &str) -> LinkageFor {
        LinkageFor {
            class: short.to_owned(),
            identifier: short.to_owned(),
            base: ide_command::sound::SOUND_BASE_CLASS,
            exportable: true,
            as2_class: false,
            clear_off: true,
        }
    }

    /// A bitmap item (its short name): as a sound's, base class flash.display.BitmapData.
    pub fn bitmap(short: &str) -> LinkageFor {
        LinkageFor {
            base: ide_command::library::BITMAP_BASE,
            ..Self::sound(short)
        }
    }
}

/// The ActionScript Linkage and Runtime Shared Library groups: Convert to Symbol's Advanced
/// section, Symbol Properties' and Sound Properties' ActionScript tab: the ✓ / ✎ button clicked, if
/// any.
pub(crate) fn linkage_groups(
    ui: &mut egui::Ui,
    l: &mut ide_command::library::ConvertLinkage,
    f: &LinkageFor,
    as3: bool,
) -> Option<ClassButton> {
    let mut clicked = None;
    let fill = |l: &mut ide_command::library::ConvertLinkage| {
        if as3 {
            if l.class_name.is_empty() {
                l.class_name = f.class.clone();
            }
            if l.base_class.is_empty() {
                l.base_class = f.base.into();
            }
        } else if l.identifier.is_empty() {
            l.identifier = f.identifier.clone();
        }
    };

    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.label("ActionScript Linkage");
        egui::Grid::new("linkage group")
            .num_columns(2)
            .min_col_width(80.0)
            .show(ui, |ui| {
                ui.label("");
                let r = ui.add_enabled(
                    !l.import_for_rs && f.exportable,
                    egui::Checkbox::new(&mut l.export_for_as, "Export for ActionScript"),
                );
                if r.changed() {
                    if l.export_for_as {
                        l.export_in_first_frame = true;
                        fill(l);
                    } else {
                        l.export_for_rs = false;
                        if f.clear_off {
                            l.class_name.clear();
                            l.base_class.clear();
                        }
                    }
                }
                ui.end_row();
                ui.label("");
                ui.add_enabled(
                    l.export_for_as,
                    egui::Checkbox::new(&mut l.export_in_first_frame, "Export in frame 1"),
                );
                ui.end_row();
                let linked = l.export_for_as || l.import_for_rs;
                ui.label("Identifier:");
                ui.add_enabled(
                    !as3 && linked,
                    egui::TextEdit::singleline(&mut l.identifier),
                );
                ui.end_row();
                ui.label("Class:");
                class_row(
                    ui,
                    &mut l.class_name,
                    linked && (as3 || f.as2_class),
                    false,
                    &mut clicked,
                );
                ui.end_row();
                ui.label("Base Class:");
                class_row(
                    ui,
                    &mut l.base_class,
                    as3 && l.export_for_as,
                    true,
                    &mut clicked,
                );
                ui.end_row();
            });
    });
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.label("Runtime Shared Library");
        egui::Grid::new("rsl group")
            .num_columns(2)
            .min_col_width(80.0)
            .show(ui, |ui| {
                ui.label("");
                let r = ui.add_enabled(
                    !l.import_for_rs && f.exportable,
                    egui::Checkbox::new(&mut l.export_for_rs, "Export for runtime sharing"),
                );
                // Sharing an export needs the symbol exported for ActionScript.
                if r.changed() && l.export_for_rs && !l.export_for_as {
                    l.export_for_as = true;
                    l.export_in_first_frame = true;
                    fill(l);
                }
                ui.end_row();
                ui.label("");
                let r = ui.add_enabled(
                    !l.export_for_as && f.exportable,
                    egui::Checkbox::new(&mut l.import_for_rs, "Import for runtime sharing"),
                );
                if r.changed() && l.import_for_rs {
                    fill(l);
                    l.base_class.clear();
                }
                ui.end_row();
                // Editable whatever is ticked, as in legacy 5.5 (kept only with sharing).
                ui.label("URL:");
                ui.text_edit_singleline(&mut l.url);
                ui.end_row();
            });
    });
    clicked
}

/// Asks before a class with no definition on the classpath is generated (Bitmap and Sound
/// Properties, Convert to Symbol): `Some(true)` for OK, `Some(false)` for Cancel.
pub(crate) fn class_warning(ctx: &egui::Context, dont: &mut bool) -> Option<bool> {
    crate::modal::alert(ctx, "class warning", |ui| {
        ui.set_max_width(420.0);
        ui.label(
            "A definition for this class could not be found in the classpath, so one will be \
             automatically generated in the SWF file upon export.",
        );
        ui.checkbox(dont, "Don't show again.");
        ui.horizontal(|ui| {
            let no = ui.button("Cancel").cancel_clicked();
            let yes = ui.button("OK").ok_clicked();
            (yes || no).then_some(yes)
        })
        .inner
    })
    .inner
}

/// The compiled clip in `doc`'s library that defines `class` (its linkage class), if any.
pub(crate) fn compiled_clip_defining(doc: &ide_model::Document, class: &str) -> Option<String> {
    if class.is_empty() {
        return None;
    }
    doc.dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMCompiledClipItem" && m.linkage_class_name.as_deref() == Some(class))
        .and_then(|m| m.name.clone())
}

/// The Symbol Properties dialog's values.
#[derive(Clone)]
pub(crate) struct PropsDialog {
    /// The symbol (full name) and its short name as edited.
    pub(crate) name: String,
    pub(crate) short: String,
    pub(crate) kind: ide_command::symbol::Kind,
    /// The Advanced section's linkage, as Convert to Symbol's.
    pub(crate) linkage: ide_command::library::ConvertLinkage,
    pub(crate) as3: bool,
    /// Enable guides for 9-slice scaling, and whether the symbol had them.
    pub(crate) scale9: bool,
    pub(crate) had_scale9: bool,
    /// The compiled clip warning being asked (its text), and its "Don't show again.".
    pub(crate) warn_clip: Option<String>,
    pub(crate) warn_dont: bool,
    /// Authortime Sharing: the source as it is now, and the source document
    /// read for a new pick (its contents taken on OK).
    pub(crate) source: Option<ide_command::library::SourceLink>,
    pub(crate) source_doc: Option<std::sync::Arc<ide_model::Document>>,
    /// Select Symbol while open.
    pub(crate) pick: Option<SelectSymbol>,
    /// Edit: OK, then the symbol edited.
    pub(crate) edit: bool,
}

/// Library ▸ Update… on symbols shared at authortime: legacy 5.5's Update Library Items: a row per
/// symbol (Label, Path shown as `./src.fla`), ticked to update; Update brings the ticked ones up to
/// date and marks them done.
pub(crate) struct UpdateDialog {
    /// Symbol, path shown, ticked, done.
    pub(crate) rows: Vec<(String, String, bool, bool)>,
    pub(crate) updated: bool,
    /// Bitmaps and sounds read again from their files, rather than shared symbols.
    pub(crate) media: bool,
}

impl UpdateDialog {
    pub(crate) fn new(s: &session::Session, names: &[String]) -> Self {
        let rows = names
            .iter()
            .filter_map(|n| {
                let l = ide_command::library::source_link(&s.doc, n)?;
                Some((n.clone(), s.source_shown(&l.file), true, false))
            })
            .collect();
        Self {
            rows,
            updated: false,
            media: false,
        }
    }

    /// The same for bitmaps and sounds.
    pub(crate) fn media(s: &session::Session, names: &[String]) -> Self {
        let rows = names
            .iter()
            .filter_map(|n| Some((n.clone(), s.item_source(n)?, true, false)))
            .collect();
        Self {
            rows,
            updated: false,
            media: true,
        }
    }

    /// The line under the list: legacy 5.5's IDS strings (two spaces in the second).
    pub(crate) fn status(&self) -> String {
        let total = self.rows.len();
        if self.updated {
            let done = self.rows.iter().filter(|r| r.3).count();
            format!("{done} of {total}  items updated.")
        } else {
            let need = self.rows.iter().filter(|r| r.2).count();
            format!("{need} of {total} items need to be updated.")
        }
    }
}

/// Symbol Properties ▸ Symbol… (and after Source File…): legacy 5.5's Select Symbol, the source
/// document's symbols with a preview of the one picked.
#[derive(Clone)]
pub(crate) struct SelectSymbol {
    pub(crate) file: String,
    pub(crate) doc: std::sync::Arc<ide_model::Document>,
    pub(crate) names: Vec<String>,
    pub(crate) picked: Option<String>,
    pub(crate) preview: Option<(egui::TextureHandle, String)>,
}

impl SelectSymbol {
    pub(crate) fn new(file: String, doc: ide_model::Document, picked: Option<String>) -> Self {
        let mut names: Vec<String> = doc
            .symbols
            .values()
            .filter_map(|f| f.item.name.clone())
            .collect();
        names.sort_by(|a, b| ide_command::symbol::natural_cmp(a, b));
        let picked = picked.filter(|p| names.contains(p));
        Self {
            file,
            doc: std::sync::Arc::new(doc),
            names,
            picked,
            preview: None,
        }
    }

    /// The dialog for a frame: `Some(true)` when OK (or a double click) took the pick,
    /// `Some(false)` when cancelled.
    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        fonts: Option<&Arc<FontDb>>,
    ) -> Option<bool> {
        let p = self;
        let (mut yes, mut no) = (false, false);
        let mut picked = p.picked.clone();
        egui::Window::new("Select Symbol")
            .collapsible(false)
            .resizable(false)
            .min_width(480.0)
            .order(egui::Order::Foreground)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    let size = egui::vec2(100.0, 100.0);
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.painter().rect_filled(rect, 0.0, egui::Color32::WHITE);
                    if let Some(name) = &picked {
                        if p.preview.as_ref().is_none_or(|(_, n)| n != name) {
                            let mut r = ide_render::Renderer::new(std::sync::Arc::clone(&p.doc));
                            if let Some(f) = fonts {
                                r = r.with_fonts(f.clone());
                            }
                            let ppp = ui.ctx().pixels_per_point();
                            let px = [(100.0 * ppp) as usize, (100.0 * ppp) as usize];
                            let (img, _, _) = library::symbol_preview(
                                &mut r,
                                name,
                                px,
                                ppp,
                                egui::Color32::WHITE,
                            );
                            let tex = ui.ctx().load_texture(
                                "select symbol preview",
                                img,
                                egui::TextureOptions::LINEAR,
                            );
                            p.preview = Some((tex, name.clone()));
                        }
                        if let Some((t, _)) = &p.preview {
                            ui.painter().image(
                                t.id(),
                                rect,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                egui::Color32::WHITE,
                            );
                        }
                    }
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(280.0, 190.0));
                        egui::ScrollArea::vertical()
                            .max_height(190.0)
                            .show(ui, |ui| {
                                ui.set_min_width(270.0);
                                symbol_tree(ui, &p.names, "", &mut picked, &mut yes);
                            });
                    });
                    ui.vertical(|ui| {
                        ui.set_min_width(80.0);
                        yes |= ui
                            .add_enabled(picked.is_some(), egui::Button::new("OK"))
                            .ok_clicked();
                        no = ui.button("Cancel").cancel_clicked();
                    });
                });
            });
        p.picked = picked;
        if yes && p.picked.is_some() {
            Some(true)
        } else if no {
            Some(false)
        } else {
            None
        }
    }
}

/// Select Symbol's list: the library's symbols as a tree, folders (`a/b`) opening to their
/// contents, legacy 5.5's.
pub(crate) fn symbol_tree(
    ui: &mut egui::Ui,
    names: &[String],
    prefix: &str,
    picked: &mut Option<String>,
    yes: &mut bool,
) {
    let mut folders: Vec<&str> = Vec::new();
    for n in names {
        let Some(rest) = n.strip_prefix(prefix) else {
            continue;
        };
        if let Some((f, _)) = rest.split_once('/')
            && !folders.contains(&f)
        {
            folders.push(f);
        }
    }
    folders.sort_by(|a, b| ide_command::symbol::natural_cmp(a, b));
    for f in folders {
        let path = format!("{prefix}{f}/");
        egui::CollapsingHeader::new(format!("📁 {f}"))
            .id_salt(("select symbol folder", &path))
            .default_open(picked.as_deref().is_some_and(|p| p.starts_with(&path)))
            .show(ui, |ui| symbol_tree(ui, names, &path, picked, yes));
    }
    for n in names {
        let Some(rest) = n.strip_prefix(prefix) else {
            continue;
        };
        if rest.contains('/') {
            continue;
        }
        let on = picked.as_deref() == Some(n.as_str());
        let r = ui.selectable_label(on, format!("▣ {rest}"));
        if r.clicked() {
            *picked = Some(n.clone());
        }
        if r.double_clicked() {
            *picked = Some(n.clone());
            *yes = true;
        }
    }
}

/// The ✓ (check) and ✎ (edit) buttons beside Class (`false`) and Base Class (`true`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassButton {
    Check(bool),
    Edit(bool),
}

pub(crate) fn kind_label(k: ide_command::symbol::Kind) -> &'static str {
    match k {
        ide_command::symbol::Kind::MovieClip => "Movie Clip",
        ide_command::symbol::Kind::Button => "Button",
        ide_command::symbol::Kind::Graphic => "Graphic",
    }
}

/// Library folder `path` (`a/b/c`) and its parents, made where missing.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn ensure_library_folder(s: &mut Session, path: &str) -> Result<(), String> {
    let mut at = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        if !at.is_empty() {
            at.push('/');
        }
        at.push_str(part);
        let exists = s
            .doc
            .dom
            .folders
            .as_ref()
            .is_some_and(|l| l.iter().any(|f| f.name.as_deref() == Some(at.as_str())));
        if !exists {
            let (c, _) = ide_command::library::new_folder(&s.doc, Some(&at), session::now())
                .map_err(|_| "Could not create folder".to_owned())?;
            s.edit("New Folder", c)?;
        }
    }
    Ok(())
}

/// The Swap Bitmap dialog's state.
pub(crate) struct SwapBitmap {
    /// The bitmap the selection shows now (dotted in the list).
    pub(crate) current: String,
    pub(crate) choice: String,
    /// The chosen bitmap's preview.
    pub(crate) preview: Option<(String, egui::TextureHandle)>,
    /// Swap Video: the library's videos listed.
    pub(crate) video: bool,
}

/// The document an item comes from (`extlib::Source`).
pub(crate) fn lib_source(
    external: &[extlib::ExternalLibrary],
    others: &[Session],
    from: extlib::Source,
) -> Option<ide_model::Document> {
    match from {
        extlib::Source::External(k) => external.get(k).map(|l| l.doc.clone()),
        extlib::Source::Document(g) => others
            .iter()
            .find(|o| !o.stale && window_group(o) == g)
            .map(|o| (*o.doc).clone()),
    }
}

impl App {
    /// The Library's dialogs (Component Definition…, Runtime Shared Library URL…) and Edit
    /// with…'s files: an item updated when its file changes.
    pub(crate) fn library_dialogs(&mut self, ctx: &egui::Context) {
        use library_tools::Answer;
        // Browse… / Custom… asked last frame: the Open dialog.
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(pick) = self.component_def.as_mut().and_then(|d| d.browse.take()) {
            let dir = self.dialog_dir();
            self.open = Some(OpenDialog {
                component: Some(pick),
                ..OpenDialog::at(dir)
            });
        }
        let picking = self.open.as_ref().is_some_and(|o| o.component.is_some());
        let fonts = self.fonts.clone();
        if let Some(d) = &mut self.component_def {
            let answer = library_tools::component_dialog(ctx, d, picking, fonts.as_deref());
            match answer {
                Answer::Open => {}
                Answer::Cancel => self.component_def = None,
                Answer::Ok(def) => {
                    let name = d.symbol.clone();
                    self.component_def = None;
                    if let Some(s) = &mut self.session {
                        let now = session::now();
                        let r = ide_command::component::define(&s.doc, &name, &def, now)
                            .map_err(|e| e.to_string())
                            .and_then(|c| s.edit("Component Definition", c));
                        if let Err(e) = r {
                            self.status = e;
                        }
                    }
                }
            }
        }
        if let Some(d) = &mut self.bitmap_props {
            use library_tools::BitmapAnswer as B;
            let publish_quality = self.session.as_ref().map_or(80, |s| {
                u32::from(ide_publish::Settings::of(&s.doc).jpeg_quality)
            });
            let as3 = self.session.as_ref().is_some_and(Self::as3);
            let mut answer = library_tools::bitmap_dialog(ctx, d, publish_quality, as3);
            // ✓ / ✎ on the ActionScript tab (✎ on a class with no file: OK, then the class's
            // template in a new script, as Sound Properties does).
            let mut template = None;
            let props = d.props.clone();
            if let B::Class(b) = answer {
                answer = B::Open;
                let base = ide_command::library::BITMAP_BASE;
                template = self.class_button(b, base, &props.linkage);
                if template.is_some() {
                    answer = B::Ok(props.clone());
                }
            }
            // OK on a class the classpath doesn't define: told first, unless Preferences ▸ Warnings
            // turned it off.
            let class = props.linkage.class_name.trim();
            if matches!(answer, B::Ok(_))
                && template.is_none()
                && as3
                && props.linkage.export_for_as
                && !class.is_empty()
                && prefs::behavior().warns(prefs::WARN_CLASS)
                && self
                    .session
                    .as_ref()
                    .is_some_and(|s| !self.class_found(s, class))
                && let Some(d) = &mut self.bitmap_props
            {
                d.warn_class = true;
                answer = B::Open;
            }
            let mut class_off = false;
            if let Some(d) = &mut self.bitmap_props
                && d.warn_class
                && let Some(yes) = class_warning(ctx, &mut d.warn_dont)
            {
                d.warn_class = false;
                if yes {
                    class_off = d.warn_dont;
                    answer = B::Ok(props);
                }
            }
            if class_off {
                self.warning_off(ctx, prefs::WARN_CLASS);
            }
            let Some(d) = &mut self.bitmap_props else {
                return;
            };
            match answer {
                B::Open | B::Class(_) => {}
                B::Cancel => self.bitmap_props = None,
                B::Update => {
                    // Update: the source read again at once (one step), the dialog shown anew.
                    let name = d.item.clone();
                    if let Some(s) = &mut self.session {
                        match s.library_action(session::LibraryAction::Update(name.clone())) {
                            Ok(()) => {
                                let px = s.renderer.bitmap_pixels(&name);
                                let keep = d.props.clone();
                                if let Some(mut n) =
                                    library_tools::BitmapDialog::new(&s.doc, &name, px)
                                {
                                    n.props = keep;
                                    *d = n;
                                }
                            }
                            Err(e) => self.status = e,
                        }
                        self.library.invalidate();
                    }
                }
                B::Import => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let item = d.item.clone();
                        self.open = Some(OpenDialog {
                            import: Some(false),
                            library: Some(file_dialog::LibraryFile::ReplaceBitmap(item)),
                            ..OpenDialog::at(self.dialog_dir())
                        });
                    }
                }
                B::Ok(p) => {
                    let name = d.item.clone();
                    self.bitmap_props = None;
                    if let Some(s) = &mut self.session {
                        let r = ide_command::library::set_bitmap_props(
                            &s.doc,
                            &name,
                            &p,
                            session::now(),
                        )
                        .map_err(|e| e.to_string())
                        .and_then(|c| s.edit("Bitmap Properties", c));
                        if let Err(e) = r {
                            self.status = e;
                        }
                        self.library.invalidate();
                    }
                    if let Some(text) = template {
                        self.scripts
                            .new_file(ide_lsp::Language::As3, None, "as", &text);
                        self.scripts_reveal = true;
                    }
                }
            }
        }
        self.video_props_dialog(ctx);
        if let Some(d) = &mut self.clip_props {
            match library_tools::clip_dialog(ctx, d) {
                Answer::Open => {}
                Answer::Cancel => self.clip_props = None,
                Answer::Ok(l) => {
                    let item = d.item.clone();
                    if let Some(s) = &mut self.session {
                        match s.set_clip_linkage(&item, &l) {
                            Ok(()) => {
                                self.clip_props = None;
                                self.library.invalidate();
                            }
                            // Stays open (legacy 5.5's message for a taken identifier).
                            Err(e) => self.status = e,
                        }
                    }
                }
            }
        }
        if let Some(u) = &mut self.rsl_url {
            match library_tools::rsl_dialog(ctx, u) {
                Answer::Open => {}
                Answer::Cancel => self.rsl_url = None,
                Answer::Ok(url) => {
                    self.rsl_url = None;
                    if let Some(s) = &mut self.session {
                        let c = ide_command::Command::SetSharedLibraryUrl(Some(url));
                        if let Err(e) = s.edit("Runtime Shared Library URL", c) {
                            self.status = e;
                        }
                    }
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !self.watched.is_empty() && self.frames.is_multiple_of(30) {
            let mut changed = Vec::new();
            for (item, path, seen) in &mut self.watched {
                let now = std::fs::metadata(&*path).and_then(|m| m.modified()).ok();
                if now.is_some() && now != *seen {
                    *seen = now;
                    changed.push(item.clone());
                }
            }
            for item in changed {
                if let Some(s) = &mut self.session
                    && let Err(e) = s.library_action(session::LibraryAction::Update(item))
                {
                    self.status = e;
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Library ▸ Edit Class: the item's class file (in the document's folder, else a class path)
    /// opened with the system's editor; when there is none, a new one from legacy 5.5's class
    /// template is saved first (legacy 5.5 opens the template as an unsaved script).
    pub(crate) fn edit_class(&mut self, item: &str) {
        let Some(s) = &self.session else { return };
        let Some(class) = library::class_of(s, item) else {
            return;
        };
        let as3 = extlib::as_version(&s.doc) >= 3;
        let base = ide_command::library::symbol_item(&s.doc, item)
            .and_then(|it| it.linkage_base_class.clone())
            .unwrap_or_else(|| {
                let button = ide_command::library::symbol_item(&s.doc, item)
                    .is_some_and(|it| it.symbol_type() == "button");
                if button {
                    "flash.display.SimpleButton"
                } else {
                    "flash.display.MovieClip"
                }
                .to_owned()
            });
        self.open_class(&class, &base, as3);
    }

    /// A class's file (beside the FLA or on the class path) opened; else a new one from the
    /// class template (`base` its base class), saved where the user picks, then opened.
    pub(crate) fn open_class(&mut self, class: &str, base: &str, as3: bool) {
        let Some(s) = &self.session else { return };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let rel = format!("{}.as", class.replace('.', "/"));
            let mut dirs: Vec<std::path::PathBuf> = s
                .file
                .as_ref()
                .and_then(|f| f.parent())
                .map(std::path::Path::to_path_buf)
                .into_iter()
                .collect();
            dirs.extend(self.publish_options(s.file.as_deref()).class_paths);
            if let Some(found) = dirs.iter().map(|d| d.join(&rel)).find(|p| p.is_file()) {
                if let Err(e) = library_tools::launch(None, &found) {
                    self.status = format!("{}: {e}", found.display());
                }
                return;
            }
            let text = library_tools::class_template(class, base, as3);
            let leaf = class.rsplit('.').next().unwrap_or(class).to_owned();
            let dir = s
                .file
                .as_ref()
                .and_then(|f| f.parent())
                .map(std::path::Path::to_path_buf)
                .unwrap_or_else(|| self.dialog_dir());
            self.open = Some(OpenDialog {
                save: Some(format!("{leaf}.as")),
                library: Some(file_dialog::LibraryFile::NewClass(text)),
                ..OpenDialog::at(dir)
            });
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (s, class, base, as3);
    }

    /// Opens library item `item`'s source file with `app`, or the system's application for
    /// it, and watches the file to update the item when it's saved.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn edit_source(
        &mut self,
        item: String,
        app: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let src = self
            .session
            .as_ref()
            .and_then(|s| s.item_source(&item))
            .ok_or_else(|| format!("{item} has no source file"))?;
        let src = std::path::PathBuf::from(src);
        let seen = std::fs::metadata(&src).and_then(|m| m.modified()).ok();
        library_tools::launch(app, &src).map_err(|e| e.to_string())?;
        self.watched.retain(|(i, _, _)| *i != item);
        self.watched.push((item, src, seen));
        Ok(())
    }

    /// A file chosen for the Library: Edit with…'s application, Edit Class's new class file,
    /// Export SWF…'s movie.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn library_file(&mut self, lf: file_dialog::LibraryFile, p: &std::path::Path) {
        use file_dialog::LibraryFile;
        let r = match lf {
            LibraryFile::EditWith(item) => self.edit_source(item, Some(p)),
            LibraryFile::NewClass(text) => crate::write_file(p, text)
                .map_err(|e| e.to_string())
                .and_then(|()| library_tools::launch(None, p).map_err(|e| e.to_string())),
            LibraryFile::SharingSource => self.sharing_source_chosen(p),
            LibraryFile::ExportSwf(symbol) => self.export_symbol_swf(&symbol, p),
            LibraryFile::ExportSwc(symbol) => self.export_symbol_swc(&symbol, p),
            LibraryFile::ReplaceVideo(item) => match self.session.as_mut() {
                Some(s) => std::fs::read(p)
                    .map_err(|e| e.to_string())
                    .and_then(|b| s.reembed_video(&item, &p.to_string_lossy(), &b))
                    .map(|()| {
                        // The dialog shows the new video, its name and type as typed.
                        if let Some(d) = &mut self.video_props
                            && let Some(mut n) = library_tools::VideoDialog::new(&s.doc, &item)
                        {
                            n.name = d.name.clone();
                            *d = n;
                        }
                        self.library.invalidate();
                        self.stage.invalidate();
                    }),
                None => Ok(()),
            },
            LibraryFile::ExportFlv(item) => match self.session.as_ref().and_then(|s| {
                s.doc
                    .dom
                    .media
                    .iter()
                    .flat_map(|l| l.iter())
                    .find(|m| m.name.as_deref() == Some(item.as_str()))
                    .map(|m| ide_publish::flv::export(&s.doc, m))
            }) {
                Some(flv) => crate::write_file(p, flv).map_err(|e| e.to_string()),
                None => Err(format!("{item}: no such video")),
            },
            LibraryFile::ReplaceBitmap(item) => match self.session.as_mut() {
                Some(s) => std::fs::read(p)
                    .map_err(|e| e.to_string())
                    .and_then(|b| s.reimport_bitmap(&item, &p.to_string_lossy(), &b))
                    .map(|()| {
                        // The dialog shows the new picture.
                        if let Some(d) = &mut self.bitmap_props {
                            let px = s.renderer.bitmap_pixels(&item);
                            let keep = d.props.clone();
                            if let Some(mut n) = library_tools::BitmapDialog::new(&s.doc, &item, px)
                            {
                                n.props = keep;
                                *d = n;
                            }
                        }
                        self.library.invalidate();
                    }),
                None => Ok(()),
            },
        };
        if let Err(e) = r {
            self.status = format!("{}: {e}", p.display());
        }
    }

    /// Export SWC File…: symbol `name` as a component SWC (`ide_publish::swc_export`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_symbol_swc(
        &mut self,
        name: &str,
        p: &std::path::Path,
    ) -> Result<(), String> {
        let s = self.session.as_ref().ok_or("No document.")?;
        let opts = self.publish_options(s.file.clone().as_deref());
        let m = ide_publish::swc_export::clip_movie(&s.doc, name, &opts)?;
        let stem = p
            .file_stem()
            .map_or_else(|| "component".into(), |s| s.to_string_lossy().into_owned());
        let swc = ide_publish::swc_export::swc_file(&m, &stem, session::now_ms());
        crate::write_file(p, swc).map_err(|e| e.to_string())?;
        self.status = format!("Exported {}", p.display());
        Ok(())
    }

    /// Convert to Compiled Clip: symbol `name`'s movie as a compiled clip item, its instances
    /// made instances of it; one History step.
    pub(crate) fn convert_to_compiled_clip(&mut self, name: &str) -> Result<(), String> {
        let s = self.session.as_ref().ok_or("No document.")?;
        let opts = self.publish_options(s.file.clone().as_deref());
        let ms = session::now_ms();
        let made = ide_publish::swc_export::compiled_clip(&s.doc, name, &opts, ms)?;
        let s = self.session.as_mut().ok_or("No document.")?;
        let (cmd, item) = ide_command::compiled_clip::convert(&s.doc, name, &made, ms / 1000)
            .map_err(|e| e.to_string())?;
        s.edit("Convert to Compiled Clip", cmd)?;
        // The converted instances moved (legacy 5.5 deselects them).
        s.selection.clear();
        self.status = format!("Converted {name} to the compiled clip {item}");
        self.library.invalidate();
        self.stage.invalidate();
        Ok(())
    }

    /// Export SWF…: symbol `name`'s timeline published as a movie of its own (the
    /// document's settings, its first scene's timeline replaced by the symbol's).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_symbol_swf(
        &mut self,
        name: &str,
        p: &std::path::Path,
    ) -> Result<(), String> {
        let s = self.session.as_ref().ok_or("No document.")?;
        let opts = self.publish_options(s.file.clone().as_deref());
        let out = ide_publish::symbol_swf(&s.doc, name, &opts)
            .ok_or_else(|| format!("{name} has no timeline"))?;
        out.write_beside(p).map_err(|e| e.to_string())?;
        self.status = format!("Exported {}", p.display());
        Ok(())
    }

    /// Insert ▸ Motion Tween's conversion to a symbol first.
    pub(crate) fn convert_and_tween(&mut self) {
        if let Some(s) = &mut self.session {
            if let Err(e) = s.convert_and_tween() {
                self.status = e;
            }
            self.library.invalidate();
            self.stage.invalidate();
        }
    }

    /// Modify ▸ Convert to Symbol and Insert ▸ New Symbol: name, type, registration point, folder
    /// and the Advanced section.
    pub(crate) fn convert_dialog(&mut self, ctx: &egui::Context) {
        use ide_command::symbol::{Kind, Registration};
        let class_found = match (&self.convert_dialog, &self.session) {
            (Some(d), Some(s)) => {
                let l = &d.linkage;
                !(d.as3 && (l.export_for_as || l.import_for_rs))
                    || l.class_name.trim().is_empty()
                    || self.class_found(s, l.class_name.trim())
            }
            _ => true,
        };
        let folders = self
            .session
            .as_ref()
            .map(|s| library_folders(&s.doc))
            .unwrap_or_default();
        let Some(d) = &mut self.convert_dialog else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        let mut class_click = None;
        let title = if d.duplicate.is_some() {
            "Duplicate Symbol"
        } else if d.new_symbol {
            "Create New Symbol"
        } else {
            "Convert to Symbol"
        };
        let modal = d.move_to.is_some() || d.warn_class;
        let short = |s: &str| s.trim().replace(' ', "");
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.add_enabled_ui(!modal, |ui| {
                    egui::Grid::new("convert").num_columns(2).show(ui, |ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(&mut d.name);
                        ui.end_row();
                        ui.label("Type:");
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("symbol type")
                                .selected_text(kind_label(d.kind))
                                .show_ui(ui, |ui| {
                                    for k in [Kind::MovieClip, Kind::Button, Kind::Graphic] {
                                        ui.selectable_value(&mut d.kind, k, kind_label(k));
                                    }
                                });
                            if !d.new_symbol {
                                ui.label("Registration:");
                                let at = (d.reg.col, d.reg.row);
                                if let Some((col, row)) = icons::registration_grid(ui, at) {
                                    d.reg = Registration { col, row };
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("Folder:");
                        let shown = match &d.folder {
                            session::SymbolFolder::Root => "Library root".to_owned(),
                            session::SymbolFolder::New(f) | session::SymbolFolder::Existing(f) => {
                                f.clone()
                            }
                        };
                        if ui.link(shown).clicked() {
                            d.move_to = Some(MoveToFolder::new(self.move_to_choice, &folders));
                        }
                        ui.end_row();
                    });
                    let label = if self.convert_advanced {
                        "Advanced ▼"
                    } else {
                        "Advanced ▶"
                    };
                    if ui.link(label).clicked() {
                        self.convert_advanced = !self.convert_advanced;
                    }
                    if self.convert_advanced {
                        class_click = convert_advanced_ui(ui, d, &short);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ok |= ui.button("OK").ok_clicked();
                        cancel = ui.button("Cancel").cancel_clicked();
                    });
                });
            });
        // Move to folder…: Library root, a new folder or one the library has.
        if let Some(m) = &mut d.move_to {
            let answer = m.show(ctx, &folders);
            if answer == Some(true) {
                self.move_to_choice = m.choice;
                d.folder = m.folder();
                d.move_to = None;
            } else if answer == Some(false) {
                d.move_to = None;
            }
        }
        // ✓ / ✎: ✎ on a class with no file goes on as OK, then opens its template.
        let mut template = None;
        if let Some(b) = class_click {
            let (kind, linkage) = (d.kind, d.linkage.clone());
            let base = ide_command::library::default_base_class(kind);
            template = self.class_button(b, base, &linkage);
            ok |= template.is_some();
        }
        let Some(d) = &mut self.convert_dialog else {
            return;
        };
        // AS3: a class with no definition on the classpath (legacy 5.5 asks on OK, unless
        // Preferences ▸ Warnings turned it off).
        if ok && template.is_none() && !class_found && prefs::behavior().warns(prefs::WARN_CLASS) {
            d.warn_class = true;
            ok = false;
        }
        let mut class_off = false;
        if d.warn_class {
            let answer = class_warning(ctx, &mut d.warn_dont);
            if answer == Some(true) {
                d.warn_class = false;
                class_off = d.warn_dont;
                ok = true;
            } else if answer == Some(false) {
                d.warn_class = false;
            }
        }
        if ok {
            let d = d.clone();
            let now = crate::session::now();
            if let Some(s) = &mut self.session {
                let reg = (!d.new_symbol).then_some(d.reg);
                let plain =
                    d.folder == session::SymbolFolder::Root && !d.linkage.any() && !d.scale9;
                let r = match (plain, reg) {
                    _ if d.duplicate.is_some() => s.duplicate_symbol_as(
                        d.duplicate.as_deref().unwrap_or_default(),
                        &d.name,
                        d.kind,
                        &d.folder,
                        &d.linkage,
                        d.scale9,
                    ),
                    (true, None) => s.new_symbol(&d.name, d.kind),
                    (true, Some(reg)) => s.convert_to_symbol(&d.name, d.kind, reg, now),
                    (false, _) => s.convert_to_symbol_with(
                        &d.name, d.kind, reg, &d.folder, &d.linkage, d.scale9, now,
                    ),
                };
                match r {
                    Ok(()) => {
                        self.convert_dialog = None;
                        if d.duplicate.is_none() {
                            self.last_convert = (d.kind, d.reg);
                        }
                        if let Some(text) = template {
                            self.scripts
                                .new_file(ide_lsp::Language::As3, None, "as", &text);
                            self.scripts_reveal = true;
                        }
                        self.library.invalidate();
                        self.stage.invalidate();
                    }
                    // Stay open to fix the name.
                    Err(e) => self.status = e,
                }
            }
        } else if (cancel || !open) && !modal {
            self.convert_dialog = None;
        }
        if class_off {
            self.warning_off(ctx, prefs::WARN_CLASS);
        }
    }

    /// Library ▸ Move to… and what dragging to a folder asks when a name there is taken: the move
    /// to make.
    pub(crate) fn move_dialogs(&mut self, ctx: &egui::Context) -> Option<Command> {
        let s = self.session.as_ref()?;
        if let Some((names, m)) = &mut self.move_items
            && let Some(ok) = m.show(ctx, &library_folders(&s.doc))
        {
            let (names, m) = (names.clone(), m.clone());
            self.move_items = None;
            if !ok {
                return None;
            }
            self.move_to_choice = m.choice;
            let folder = match m.folder() {
                session::SymbolFolder::Root => String::new(),
                session::SymbolFolder::New(f) | session::SymbolFolder::Existing(f) => f,
            };
            if ide_command::library::move_clashes(&s.doc, &folder, &names) {
                return Some(Command::LibraryMoveAsk(folder, names));
            }
            let a = session::LibraryAction::MoveToFolder(folder, names, false);
            return Some(Command::Library(a));
        }
        if let Some((folder, names, how)) = &mut self.move_ask
            && let Some(ok) = extlib::conflict_window(ctx, how, false)
        {
            let replace = *how == ide_command::library::Conflict::Replace;
            let a = session::LibraryAction::MoveToFolder(folder.clone(), names.clone(), replace);
            self.move_ask = None;
            return ok.then_some(Command::Library(a));
        }
        None
    }

    /// The ActionScript settings' Document class ✓: legacy 5.5's answer.
    pub(crate) fn check_class_text(&self, class: &str) -> String {
        let Some(s) = &self.session else {
            return String::new();
        };
        if let Some(p) = self.class_file(s, class) {
            return format!(
                "The definition for this class was found at {}.",
                p.display()
            );
        }
        if as_api::api(true).classes.iter().any(|c| c.qname() == class) {
            return format!(
                "The main timeline won't support frame scripts because the compiled clip '' \
                 contains a definition for {class}. To override the {class} definition, place \
                 a custom class file within your classpath."
            );
        }
        "A definition for the document class could not be found in the classpath, so one \
         will be automatically generated in the SWF file upon export."
            .into()
    }

    /// The `.as` file of class `class`, by the document or on its class path.
    pub(crate) fn class_file(
        &self,
        s: &session::Session,
        class: &str,
    ) -> Option<std::path::PathBuf> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if class.is_empty() {
                return None;
            }
            let rel = format!("{}.as", class.replace('.', "/"));
            let mut dirs: Vec<std::path::PathBuf> = s
                .file
                .as_ref()
                .and_then(|f| f.parent())
                .map(std::path::Path::to_path_buf)
                .into_iter()
                .collect();
            dirs.extend(self.publish_options(s.file.as_deref()).class_paths);
            dirs.iter().map(|d| d.join(&rel)).find(|p| p.is_file())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (s, class);
            None
        }
    }

    /// Whether ActionScript 3.0 class `class` has a definition: a built-in class, or a
    /// `.as` file by the document or on its class path.
    pub(crate) fn class_found(&self, s: &session::Session, class: &str) -> bool {
        as_api::api(true).classes.iter().any(|c| c.qname() == class)
            || self.class_file(s, class).is_some()
    }

    /// Symbol Properties as legacy 5.5's: Name, Type; OK, Cancel, Edit; the Advanced section:
    /// 9-slice guides, ActionScript Linkage (with the ✓ / ✎ buttons), Runtime Shared Library and
    /// Authortime Sharing (Source File…, Symbol…, Update automatically).
    pub(crate) fn props_dialog(&mut self, ctx: &egui::Context) {
        use ide_command::symbol::Kind;
        let shown = |file: &str| {
            self.session
                .as_ref()
                .map_or_else(|| file.to_owned(), |s| s.source_shown(file))
        };
        let Some(d) = &mut self.props_dialog else {
            return;
        };
        let file_shown = d
            .source
            .as_ref()
            .map(|l| shown(&l.file))
            .unwrap_or_default();
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        let mut class_click = None;
        let (mut browse, mut pick_symbol) = (false, false);
        let advanced = self.convert_advanced;
        let mut toggle = false;
        let blocked = d.pick.is_some() || self.class_alert.is_some();
        egui::Window::new("Symbol Properties")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.add_enabled_ui(!blocked, |ui| {
                    ui.horizontal(|ui| {
                        egui::Grid::new("symbol props")
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.label("Name:");
                                ui.text_edit_singleline(&mut d.short);
                                ui.end_row();
                                ui.label("Type:");
                                egui::ComboBox::from_id_salt("props type")
                                    .selected_text(kind_label(d.kind))
                                    .show_ui(ui, |ui| {
                                        for k in [Kind::MovieClip, Kind::Button, Kind::Graphic] {
                                            ui.selectable_value(&mut d.kind, k, kind_label(k));
                                        }
                                    });
                                ui.end_row();
                            });
                        ui.vertical(|ui| {
                            ok |= ui.button("OK").ok_clicked();
                            cancel = ui.button("Cancel").cancel_clicked();
                            if ui.button("Edit").clicked() {
                                d.edit = true;
                                ok = true;
                            }
                        });
                    });
                    let label = if advanced {
                        "Advanced ▼"
                    } else {
                        "Advanced ▶"
                    };
                    toggle = ui.link(label).clicked();
                    if !advanced {
                        return;
                    }
                    ui.checkbox(&mut d.scale9, "Enable guides for 9-slice scaling");
                    let short = |n: &str| n.rsplit('/').next().unwrap_or(n).replace(' ', "");
                    let name = d.name.clone();
                    class_click = linkage_groups(
                        ui,
                        &mut d.linkage,
                        &LinkageFor::symbol(d.kind, &name, &short),
                        d.as3,
                    );
                    ui.group(|ui| {
                        ui.set_width(ui.available_width());
                        ui.label("Authortime Sharing");
                        // Projects' shared assets aren't offered (greyed, as in legacy 5.5 outside
                        // a project).
                        ui.add_enabled(false, egui::Button::new("Share with Project"));
                        ui.horizontal(|ui| {
                            browse = ui.button("Source File...").clicked();
                            ui.label(format!("File: {file_shown}"));
                        });
                        let linked = d.source.is_some();
                        ui.horizontal(|ui| {
                            pick_symbol = ui
                                .add_enabled(linked, egui::Button::new("Symbol..."))
                                .clicked();
                            let sym = d.source.as_ref().map_or("", |l| l.symbol.as_str());
                            ui.label(format!("Symbol name: {sym}"));
                        });
                        let mut auto = d.source.as_ref().is_some_and(|l| l.auto);
                        if ui
                            .add_enabled(
                                linked,
                                egui::Checkbox::new(&mut auto, "Update automatically"),
                            )
                            .changed()
                            && let Some(l) = &mut d.source
                        {
                            l.auto = auto;
                        }
                    });
                });
            });
        if toggle {
            self.convert_advanced = !self.convert_advanced;
        }
        // Source File…: an FLA chosen, then Select Symbol on its symbols.
        if browse {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.open = Some(OpenDialog {
                    library: Some(file_dialog::LibraryFile::SharingSource),
                    ..OpenDialog::at(self.dialog_dir())
                });
            }
        }
        let Some(d) = &mut self.props_dialog else {
            return;
        };
        if pick_symbol
            && let Some(l) = d.source.clone()
            && let Some(s) = &self.session
        {
            match s.load_source(&l.file) {
                Ok(doc) => d.pick = Some(SelectSymbol::new(l.file, doc, Some(l.symbol))),
                Err(e) => self.status = e,
            }
        }
        // Select Symbol: OK takes the pick as the source (its contents taken on OK).
        if let Some(p) = &mut d.pick {
            let answer = p.show(ctx, self.fonts.as_ref());
            let (yes, no) = (answer == Some(true), answer == Some(false));
            if yes && let Some(sym) = p.picked.clone() {
                let auto = d.source.as_ref().is_some_and(|l| l.auto);
                d.source = Some(ide_command::library::SourceLink {
                    file: p.file.clone(),
                    symbol: sym,
                    auto,
                });
                d.source_doc = Some(std::sync::Arc::clone(&p.doc));
                d.pick = None;
            } else if no {
                d.pick = None;
            }
            ok = false;
            cancel = false;
            open = true;
        }
        // ✓ / ✎.
        let mut template = None;
        if let Some(b) = class_click {
            let (kind, linkage) = (d.kind, d.linkage.clone());
            let base = ide_command::library::default_base_class(kind);
            if let Some(t) = self.class_button(b, base, &linkage) {
                template = Some(t);
                ok = true;
            }
        }
        let Some(d) = &mut self.props_dialog else {
            return;
        };
        // A class a compiled clip in the library defines: legacy 5.5 asks on OK; Cancel goes back
        // to the dialog.
        if ok
            && d.warn_clip.is_none()
            && d.linkage.export_for_as
            && prefs::behavior().warns(prefs::WARN_COMPILED_CLIP)
            && let Some(s) = &self.session
            && let Some(clip) = compiled_clip_defining(&s.doc, d.linkage.class_name.trim())
        {
            d.warn_clip = Some(warnings::compiled_clip_text(
                &clip,
                d.linkage.class_name.trim(),
            ));
            ok = false;
        }
        let mut clip_off = false;
        if let Some(text) = d.warn_clip.clone() {
            let (mut yes, mut no) = (false, false);
            egui::Window::new(PRODUCT)
                .id(egui::Id::new("compiled clip class warning"))
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .show_modal(ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(text);
                    ui.checkbox(&mut d.warn_dont, "Don't show again.");
                    ui.horizontal(|ui| {
                        no = ui.button("Cancel").cancel_clicked();
                        yes = ui.button("OK").ok_clicked();
                    });
                });
            if yes {
                clip_off = d.warn_dont;
                ok = true;
            } else if no {
                d.warn_clip = None;
                d.edit = false;
            }
            cancel = false;
            open = true;
        }
        if clip_off {
            self.warning_off(ctx, prefs::WARN_COMPILED_CLIP);
        }
        let Some(d) = &mut self.props_dialog else {
            return;
        };
        if ok {
            let d = d.clone();
            self.apply_props(d, template);
        } else if cancel || !open {
            self.props_dialog = None;
        }
    }

    /// Symbol Properties' OK (or Edit, or ✎ on a class with no file: `template`): one
    /// "Symbol Properties" step; the dialog closes unless it fails.
    pub(crate) fn apply_props(&mut self, d: PropsDialog, template: Option<String>) {
        if let Some(s) = &mut self.session {
            let steps = s.history.position();
            let mut name = d.name.clone();
            let short = d.short.trim();
            let r = (|| {
                if short != d.name.rsplit('/').next().unwrap_or(&d.name) {
                    s.library_action(session::LibraryAction::Rename(
                        name.clone(),
                        short.to_owned(),
                    ))?;
                    name = s.selected_item.clone().unwrap_or(name.clone());
                }
                // Turned on: guides a quarter in from the content's edges (strokes included), as
                // legacy 5.5 places them; turned off: none.
                let grid = (d.scale9 != d.had_scale9).then(|| {
                    d.scale9.then(|| {
                        let t = ide_render::TimelineRef::Symbol(name.clone());
                        let b = s.renderer.timeline_bounds(&t, 0, true).unwrap_or([0.0; 4]);
                        ide_command::library::default_scale_grid(b)
                    })
                });
                s.library_action(session::LibraryAction::Properties(
                    name.clone(),
                    d.kind,
                    d.linkage.clone(),
                    grid,
                ))?;
                // Authortime Sharing: a new source symbol's contents taken; Update
                // automatically alone just set.
                let lib = ide_command::library::source_link;
                match (&d.source, &d.source_doc) {
                    (Some(l), Some(src)) => {
                        let c = ide_command::library::link_source(
                            &s.doc,
                            &name,
                            src,
                            l,
                            session::now(),
                        )
                        .map_err(|e| e.to_string())?;
                        s.edit("Symbol Properties", c)?;
                    }
                    (Some(l), None) if lib(&s.doc, &name).is_some_and(|o| o.auto != l.auto) => {
                        let c = ide_command::library::set_source_auto(&s.doc, &name, l.auto)
                            .map_err(|e| e.to_string())?;
                        s.edit("Symbol Properties", c)?;
                    }
                    _ => {}
                }
                Ok::<String, String>(name)
            })();
            // One step, as legacy 5.5 makes it.
            let n = s.history.position().saturating_sub(steps);
            s.history.merge_last(n, "Symbol Properties");
            match r {
                Ok(name) => {
                    self.props_dialog = None;
                    if d.edit {
                        s.edit_symbol(&name);
                    }
                    if let Some(text) = template {
                        self.scripts
                            .new_file(ide_lsp::Language::As3, None, "as", &text);
                        self.scripts_reveal = true;
                    }
                    self.library.invalidate();
                    self.stage.invalidate();
                }
                Err(e) => self.status = e,
            }
        }
    }

    /// Update Library Items (see [`UpdateDialog`]).
    pub(crate) fn update_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.update_dialog else {
            return;
        };
        let (mut close, mut update) = (false, false);
        let mut open = true;
        egui::Window::new("Update Library Items")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(400.0, 130.0));
                    egui::Grid::new("update items")
                        .num_columns(2)
                        .min_col_width(140.0)
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("Label");
                            ui.strong("Path");
                            ui.end_row();
                            for (name, path, tick, done) in &mut d.rows {
                                if *done {
                                    ui.label(format!("✔ {name}"));
                                } else {
                                    ui.checkbox(tick, name.as_str());
                                }
                                ui.label(path.as_str());
                                ui.end_row();
                            }
                        });
                });
                ui.label(d.status());
                ui.horizontal(|ui| {
                    // Close is the default too.
                    close = ui.button("Close").only_clicked();
                    update = ui.button("Update").clicked();
                });
            });
        if update && let Some(s) = &mut self.session {
            for (name, _, tick, done) in &mut d.rows {
                if *tick && !*done {
                    // Done even when the source is no newer, as legacy 5.5 says it.
                    let r = if d.media {
                        s.library_action(session::LibraryAction::Update(name.clone()))
                    } else {
                        s.update_symbol_source(name).map(|_| ())
                    };
                    match r {
                        Ok(()) => *done = true,
                        Err(e) => self.status = e,
                    }
                }
            }
            d.updated = true;
            self.library.invalidate();
            self.stage.invalidate();
        }
        if close || !open {
            self.update_dialog = None;
        }
    }

    /// Update automatically: as SplashCraft comes back to the front, the symbols that ask for it
    /// brought up to date with their sources.
    pub(crate) fn auto_update_sources(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let back = focused && !self.was_focused;
        self.was_focused = focused;
        if back
            && let Some(s) = &mut self.session
            && s.auto_update_sources() > 0
        {
            self.library.invalidate();
            self.stage.invalidate();
        }
    }

    /// Symbol Properties ▸ Source File… chose `path`: Select Symbol on its symbols, or legacy 5.5's
    /// refusal of the document itself.
    pub(crate) fn sharing_source_chosen(&mut self, path: &std::path::Path) -> Result<(), String> {
        let Some(s) = &self.session else {
            return Ok(());
        };
        if s.file.as_deref() == Some(path) {
            return Err(
                "The document containing a symbol cannot also be set as the symbol's \
                        source file."
                    .into(),
            );
        }
        let file = path.to_string_lossy().into_owned();
        let doc = s.load_source(&file)?;
        if let Some(d) = &mut self.props_dialog {
            let keep = d.source.as_ref().map(|l| l.symbol.clone());
            d.pick = Some(SelectSymbol::new(file, doc, keep));
        }
        Ok(())
    }

    /// The ✓ / ✎ buttons beside Class and Base Class (Convert to Symbol, Symbol Properties). ✓ says
    /// where the class is defined (or that it is generated, or native); ✎ opens its file.
    /// `Some(text)`: a class with no file, ✎: the dialog goes on as OK, then a new script holds
    /// `text` (its class template).
    pub(crate) fn class_button(
        &mut self,
        b: ClassButton,
        default_base: &str,
        l: &ide_command::library::ConvertLinkage,
    ) -> Option<String> {
        let s = self.session.as_ref()?;
        if extlib::as_version(&s.doc) < 3 {
            self.class_alert = Some((
                "This feature is not supported by ActionScript 2.0. To use this feature, you \
                 must target ActionScript 3.0."
                    .into(),
                true,
            ));
            return None;
        }
        let class = match b {
            ClassButton::Check(x) | ClassButton::Edit(x) => {
                if x {
                    Some(l.base_class.trim())
                        .filter(|c| !c.is_empty())
                        .unwrap_or(default_base)
                } else {
                    l.class_name.trim()
                }
            }
        };
        if class.is_empty() {
            return None;
        }
        let native = as_api::api(true).classes.iter().any(|c| c.qname() == class);
        let file = self.class_file(s, class);
        let clip = compiled_clip_defining(&s.doc, class);
        const NATIVE: &str = "The base class specified is a native class and will be defined in \
                              the player at runtime. It cannot be edited.";
        let alert = |t: String| Some((t, false));
        let text = match (b, native, &file, &clip) {
            (_, true, _, _) => alert(NATIVE.into()),
            (ClassButton::Check(_), _, Some(f), _) => alert(format!(
                "The definition for this class was found at {}.",
                f.display()
            )),
            (ClassButton::Check(_), _, None, Some(c)) => alert(format!(
                "The definition for this class was found at {c} (CompiledClip)"
            )),
            (ClassButton::Check(false), ..) => alert(
                "A definition for this class could not be found in the classpath, so one will be \
                 automatically generated in the SWF file upon export."
                    .into(),
            ),
            (ClassButton::Edit(_), _, Some(f), _) => {
                let f = f.clone();
                self.scripts.open(&f);
                self.scripts_reveal = true;
                return None;
            }
            (ClassButton::Check(true) | ClassButton::Edit(true), ..) => alert(format!(
                "A definition for the base class could not be found in the classpath. Please \
                 enter the name of a class that is defined in the classpath, or enter the \
                 default base class '{default_base}'."
            )),
            (ClassButton::Edit(false), ..) => {
                let b = Some(l.base_class.trim())
                    .filter(|c| !c.is_empty())
                    .unwrap_or(default_base);
                return Some(library_tools::class_template(class, b, true));
            }
        };
        self.class_alert = text;
        None
    }

    /// The ✓ / ✎ buttons' alert (with Publish Settings… for the ActionScript 2.0 one).
    pub(crate) fn class_alert_frame(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.scripts_reveal) {
            self.show_pane(ctx, dock::Pane::Panel(PANEL_TABS[SCRIPTS_TAB].0.into()));
        }
        let Some((text, publish)) = self.class_alert.clone() else {
            return;
        };
        let (mut ok, mut settings) = (false, false);
        egui::Window::new(PRODUCT)
            .id(egui::Id::new("class alert"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show_modal(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(text);
                ui.horizontal(|ui| {
                    if publish {
                        settings = ui.button("Publish Settings...").clicked();
                    }
                    ok = ui.button("OK").only_clicked();
                });
            });
        if ok || settings {
            self.class_alert = self.next_alerts.pop_front().map(|t| (t, false));
        }
        if settings {
            self.run_command(ctx, Command::PublishSettings);
        }
    }

    /// Edit Envelope (asked for by the Properties panel) and Sound Properties.
    pub(crate) fn sound_dialogs(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.session else {
            self.envelope_dialog = None;
            self.ease_dialog = None;
            self.sound_props = None;
            return;
        };
        if let Some((layer, start)) = s.open_envelope.take() {
            self.envelope_dialog = sound::EnvelopeDialog::new(s, layer, start);
        }
        if let Some((layer, start)) = s.open_ease.take() {
            self.ease_dialog = ease_dialog::EaseDialog::new(s, layer, start);
        }
        if let Some(d) = &mut self.ease_dialog
            && let Some(a) = d.show(ctx, s)
        {
            if let ease_dialog::EaseAnswer::Ok {
                curves,
                single,
                edited,
            } = a
            {
                let r = s
                    .timeline_ref_keyframe(d.layer, d.start)
                    .ok_or_else(|| "the tween is gone".to_owned())
                    .and_then(|fp| {
                        ide_command::custom_ease::commit_dialog(
                            &s.doc, &fp, &curves, single, edited,
                        )
                        .map_err(|e| e.to_string())
                    })
                    .and_then(|c| s.edit("Custom Ease", c));
                if let Err(e) = r {
                    self.status = e;
                }
            }
            self.ease_dialog = None;
        }
        if let Some(d) = &mut self.envelope_dialog
            && let Some(a) = d.show(ctx, s)
        {
            if let sound::EnvelopeAnswer::Ok(fs) = a {
                let sel = session::FrameSel {
                    layers: (d.layer, d.layer),
                    frames: (d.start, d.start + 1),
                };
                let keep = s.frame_sel;
                let op = ide_command::frames::Op::Sound(d.start, Some(fs));
                if let Err(e) = s.frames_op("Sound", sel, &op) {
                    self.status = e;
                }
                s.frame_sel = keep;
            }
            self.envelope_dialog = None;
        }
        let as3 = Self::as3(s);
        let mut a = match &mut self.sound_props {
            Some(d) => d.show(ctx, s, as3),
            None => return,
        };
        // ✓ / ✎ on the ActionScript tab (✎ on a class with no file: OK, then the class's
        // template in a new script, as Symbol Properties does).
        let mut template = None;
        if let Some(sound::SoundPropsAnswer::Class(b, l)) = &a {
            let (b, l) = (*b, l.clone());
            a = None;
            if let Some(t) = self.class_button(b, ide_command::sound::SOUND_BASE_CLASS, &l) {
                template = Some(t);
                a = self.sound_props.as_ref().map(|d| d.ok_answer());
            }
        }
        // OK on an ActionScript 3.0 class the classpath doesn't define: legacy 5.5 asks first,
        // unless Preferences ▸ Warnings turned it off.
        if let Some(sound::SoundPropsAnswer::Ok { linkage, .. }) = &a
            && template.is_none()
            && as3
            && linkage.export_for_as
            && !linkage.class_name.trim().is_empty()
            && prefs::behavior().warns(prefs::WARN_CLASS)
            && self
                .session
                .as_ref()
                .is_some_and(|s| !self.class_found(s, linkage.class_name.trim()))
            && let Some(d) = &mut self.sound_props
        {
            d.pending = a.take();
            d.warn_class = true;
        }
        let mut class_off = false;
        if let Some(d) = &mut self.sound_props
            && d.warn_class
        {
            let answer = class_warning(ctx, &mut d.warn_dont);
            if answer == Some(true) {
                d.warn_class = false;
                class_off = d.warn_dont;
                a = d.pending.take();
            } else if answer == Some(false) {
                d.warn_class = false;
                d.pending = None;
            }
        }
        if class_off {
            self.warning_off(ctx, prefs::WARN_CLASS);
        }
        let (Some(s), Some(d)) = (&mut self.session, &mut self.sound_props) else {
            return;
        };
        if let Some(a) = a {
            match a {
                sound::SoundPropsAnswer::Class(..) => {}
                sound::SoundPropsAnswer::Cancel => self.sound_props = None,
                sound::SoundPropsAnswer::Ok {
                    rename,
                    compression,
                    linkage,
                    device,
                } => {
                    let mut name = d.name.clone();
                    let r = (|| {
                        if let Some(to) = rename {
                            s.library_action(session::LibraryAction::Rename(name.clone(), to))?;
                            name = s.selected_item.clone().unwrap_or(name.clone());
                        }
                        s.sound_properties(&name, compression, &linkage, &device)
                    })();
                    match r {
                        Ok(()) => {
                            self.sound_props = None;
                            self.library.invalidate();
                            if let Some(text) = template {
                                self.scripts
                                    .new_file(ide_lsp::Language::As3, None, "as", &text);
                                self.scripts_reveal = true;
                            }
                        }
                        Err(e) => self.status = e,
                    }
                }
                sound::SoundPropsAnswer::Update => {
                    let name = d.name.clone();
                    self.status = match s.update_sound(&name) {
                        Ok(()) => format!("Updated {name}"),
                        Err(e) => e,
                    };
                    self.library.invalidate();
                }
                sound::SoundPropsAnswer::Import => {
                    self.replace_sound = Some(d.name.clone());
                    self.open_import_dialog(false);
                }
            }
        }
    }

    /// Modify ▸ Symbol ▸ Duplicate Symbol: legacy 5.5's dialog, "Symbol name:" with "<name> copy"
    /// filled in, OK and Cancel.
    pub(crate) fn duplicate_symbol_dialog(&mut self, ctx: &egui::Context) {
        let Some(name) = &mut self.duplicate_symbol else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Duplicate Symbol")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.label("Symbol name:");
                    let mut out = egui::TextEdit::singleline(name)
                        .desired_width(250.0)
                        .show(ui);
                    let r = out.response.clone();
                    // Opened with the name selected, as legacy 5.5 does.
                    let first = ui.memory(|m| m.focused().is_none());
                    if first {
                        r.request_focus();
                        let all = egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(name.chars().count()),
                        );
                        out.state.cursor.set_char_range(Some(all));
                        out.state.store(ui.ctx(), r.id);
                    }
                    ui.vertical(|ui| {
                        ok |= ui
                            .add_sized([80.0, 22.0], egui::Button::new("OK"))
                            .ok_clicked();
                        cancel = ui
                            .add_sized([80.0, 22.0], egui::Button::new("Cancel"))
                            .cancel_clicked();
                    });
                });
            });
        if ok {
            let name = name.clone();
            let now = crate::session::now();
            if let Some(s) = &mut self.session {
                match s.duplicate_symbol(&name, now) {
                    Ok(()) => {
                        self.duplicate_symbol = None;
                        self.stage.invalidate();
                    }
                    // A taken or empty name: the dialog stays open.
                    Err(e) => self.status = e,
                }
            }
        } else if cancel || !open {
            self.duplicate_symbol = None;
        }
    }

    /// Modify ▸ Bitmap ▸ Swap Bitmap: pick the bitmap the selected bitmap instances show. As legacy
    /// 5.5's: the chosen bitmap's preview on the left, the library's bitmaps with a dot by the one
    /// shown now, OK and Cancel.
    pub(crate) fn swap_bitmap_dialog(&mut self, ctx: &egui::Context) {
        let (Some(d), Some(s)) = (&mut self.swap_bitmap, &mut self.session) else {
            return;
        };
        let names = if d.video {
            s.video_names()
        } else {
            s.bitmap_names()
        };
        // Swap Video's preview is the Library's: an embedded video's frame, nothing for a video
        // object.
        if d.preview.as_ref().is_none_or(|(n, _)| *n != d.choice) {
            let pixels = if d.video {
                s.renderer.video_pixels(&d.choice, 0)
            } else {
                s.renderer.bitmap_pixels(&d.choice)
            };
            d.preview = pixels
                .filter(|(w, h, _)| *w > 0 && *h > 0)
                .map(|(w, h, px)| {
                    let pixels = px
                        .iter()
                        .map(|&v| {
                            // Premultiplied over white.
                            let a = v >> 24;
                            let c = |sh: u32| (((v >> sh) & 0xFF) + (255 - a)).min(255) as u8;
                            egui::Color32::from_rgb(c(16), c(8), c(0))
                        })
                        .collect();
                    let image = egui::ColorImage::new([w as usize, h as usize], pixels);
                    let tex = ctx.load_texture(
                        "swap bitmap preview",
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    (d.choice.clone(), tex)
                });
        }
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(if d.video { "Swap Video" } else { "Swap Bitmap" })
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(100.0, 100.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 0.0, egui::Color32::WHITE);
                    if let Some((_, t)) = &d.preview {
                        let size = t.size_vec2();
                        let k = (rect.width() / size.x).min(rect.height() / size.y);
                        let r = egui::Rect::from_center_size(rect.center(), size * k);
                        ui.painter().image(
                            t.id(),
                            r,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    egui::Frame::new()
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            ui.set_width(300.0);
                            egui::ScrollArea::vertical()
                                .max_height(200.0)
                                .min_scrolled_height(200.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(292.0);
                                    ui.with_layout(
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            for n in &names {
                                                let dot =
                                                    if *n == d.current { "●  " } else { "    " };
                                                let r = ui.selectable_label(
                                                    d.choice == *n,
                                                    format!("{dot}{n}"),
                                                );
                                                if r.clicked() {
                                                    d.choice = n.clone();
                                                }
                                                if r.double_clicked() {
                                                    d.choice = n.clone();
                                                    ok = true;
                                                }
                                            }
                                        },
                                    );
                                });
                        });
                    ui.vertical(|ui| {
                        ok |= ui
                            .add_sized([80.0, 22.0], egui::Button::new("OK"))
                            .ok_clicked();
                        cancel = ui
                            .add_sized([80.0, 22.0], egui::Button::new("Cancel"))
                            .cancel_clicked();
                    });
                });
            });
        if ok {
            let name = d.choice.clone();
            let same = name == d.current;
            self.swap_bitmap = None;
            if !same && let Some(s) = &mut self.session {
                match s.swap_bitmap(&name) {
                    Ok(()) => self.stage.invalidate(),
                    Err(e) => self.status = e,
                }
            }
        } else if cancel || !open {
            self.swap_bitmap = None;
        }
    }

    /// Modify ▸ Symbol ▸ Swap Symbol: pick the symbol the selected instances show.
    pub(crate) fn swap_dialog(&mut self, ctx: &egui::Context) {
        let (Some(choice), Some(s)) = (&mut self.swap_dialog, &self.session) else {
            return;
        };
        let names = s.symbol_names();
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Swap Symbol")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for n in &names {
                            let r = ui.selectable_label(choice == n, n);
                            if r.clicked() {
                                *choice = n.clone();
                            }
                            if r.double_clicked() {
                                *choice = n.clone();
                                ok = true;
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ok |= ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        if ok {
            let name = choice.clone();
            self.swap_dialog = None;
            if let Some(s) = &mut self.session {
                match s.swap_symbol(&name) {
                    Ok(()) => self.stage.invalidate(),
                    Err(e) => self.status = e,
                }
            }
        } else if cancel || !open {
            self.swap_dialog = None;
        }
    }
}
