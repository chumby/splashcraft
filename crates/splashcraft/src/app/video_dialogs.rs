//! Import Video and the Video Properties of the Library.

use crate::*;

/// The Video Import wizard's file and choices.
pub(crate) struct VideoImport {
    pub(crate) source: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) embed: ide_command::video_import::Embed,
    /// Load external video with playback component (FLVPlayback) rather than embed.
    pub(crate) component: bool,
    /// The wizard's page: deployment, then Embedding or Skinning.
    pub(crate) page: u8,
    /// The skin (a file in `FLVPlayback Skins/ActionScript 3.0`, empty for None) and its colour.
    pub(crate) skin: String,
    pub(crate) color: [u8; 3],
    /// "Already deployed to a web server or a streaming media server": the video's URL, played
    /// by the component.
    pub(crate) deployed: bool,
    pub(crate) url: String,
    /// Skinning's "Custom Skin URL" and its URL.
    pub(crate) custom_skin: bool,
    pub(crate) skin_url: String,
    /// The Finish page's "After importing video, view video topics in SplashCraft Help".
    pub(crate) help_after: bool,
}

impl VideoImport {
    pub(crate) fn new(source: String, bytes: Vec<u8>, as3: bool) -> Self {
        VideoImport {
            source,
            bytes,
            embed: Default::default(),
            component: true,
            page: 0,
            skin: flvplayback_default_skin(as3).into(),
            color: [0x66, 0x66, 0x66],
            deployed: false,
            url: String::new(),
            custom_skin: false,
            skin_url: String::new(),
            help_after: false,
        }
    }

    /// What the component plays: the URL, or the file.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn video(&self) -> &str {
        if self.deployed {
            &self.url
        } else {
            &self.source
        }
    }

    /// The component's skin parameter: the custom URL, the skin's file name, or empty for None.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn skin_value(&self) -> &str {
        if self.custom_skin {
            &self.skin_url
        } else {
            &self.skin
        }
    }
}

/// The playback component's SWC and skins for an ActionScript 3.0 or 2.0 document (legacy 5.5's
/// Configuration, copied into the settings folder): `Components/Video/FLVPlaybackAS3.swc` or
/// `FLVPlaybackAS2.swc`, `FLVPlayback Skins/ActionScript 3.0` or `2.0/*.swf`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn flvplayback_swc(as3: bool) -> Option<Vec<u8>> {
    let f = if as3 {
        "Video/FLVPlaybackAS3.swc"
    } else {
        "Video/FLVPlaybackAS2.swc"
    };
    std::fs::read(extlib::settings_dir("Components")?.join(f)).ok()
}

/// Whether `name` is video Import Video takes (by its extension).
pub(crate) fn is_video_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    file_dialog::IMPORT_VIDEO
        .iter()
        .any(|e| lower.rsplit_once('.').is_some_and(|(_, x)| x == *e))
}

/// The wizard's default skin.
pub(crate) fn flvplayback_default_skin(as3: bool) -> &'static str {
    if as3 {
        "MinimaFlatCustomColorPlayBackSeekCounterVolMute.swf"
    } else {
        "ClearOverPlaySeekMute.swf"
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn flvplayback_skins(as3: bool) -> (Option<std::path::PathBuf>, Vec<String>) {
    let folder = if as3 {
        "ActionScript 3.0"
    } else {
        "ActionScript 2.0"
    };
    let Some(dir) = extlib::settings_dir("FLVPlayback Skins").map(|d| d.join(folder)) else {
        return (None, Vec::new());
    };
    let mut v: Vec<String> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.to_ascii_lowercase().ends_with(".swf"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    (Some(dir), v)
}

impl App {
    /// Library ▸ New Video: legacy 5.5's Video Properties for a new item, its name and type. Only a
    /// video object for ActionScript can be made (embedding needs Import Video).
    pub(crate) fn video_dialog(&mut self, ctx: &egui::Context) {
        let Some(name) = &mut self.video_dialog else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Video Properties")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                egui::Grid::new("video props")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Symbol:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("Type:");
                        ui.vertical(|ui| {
                            ui.add_enabled(
                                false,
                                egui::RadioButton::new(
                                    false,
                                    "Embedded (synchronized with timeline)",
                                ),
                            );
                            let _ = ui.radio(true, "Video (ActionScript-controlled)");
                        });
                        ui.end_row();
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ok |= ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        if ok {
            let name = name.trim().to_owned();
            if let Some(s) = &mut self.session {
                match s.library_action(session::LibraryAction::NewVideo(name)) {
                    Ok(()) => {
                        self.video_dialog = None;
                        self.library.invalidate();
                    }
                    // Stay open to fix the name.
                    Err(e) => self.status = e,
                }
            }
        } else if cancel || !open {
            self.video_dialog = None;
        }
    }

    /// The Video Import wizard for an FLV, as legacy 5.5's: how to use the video (Load external
    /// video with playback component, in an ActionScript 3.0 document with the FLVPlayback SWC in
    /// the settings folder, or Embed FLV in SWF and play in timeline), then Skinning (the skin and
    /// its colour) or Embedding (the symbol type and its three choices). Legacy 5.5's mobile
    /// bundles aren't offered.
    pub(crate) fn video_import_dialog(&mut self, ctx: &egui::Context) {
        let Some(v) = &mut self.video_import else {
            return;
        };
        let as3 = self
            .session
            .as_ref()
            .is_some_and(|s| ide_publish::Settings::of(&s.doc).as_version >= 3);
        #[cfg(not(target_arch = "wasm32"))]
        let can_component = flvplayback_swc(as3).is_some();
        #[cfg(target_arch = "wasm32")]
        let can_component = false;
        #[cfg(not(target_arch = "wasm32"))]
        let (skin_dir, skins) = flvplayback_skins(as3);
        #[cfg(target_arch = "wasm32")]
        let (skin_dir, skins): (Option<std::path::PathBuf>, Vec<String>) = (None, Vec::new());
        if !can_component {
            v.component = false;
        }
        // Only an FLV can be embedded; other video is played by the component.
        let embed_bad = !v.deployed
            && !v.component
            && !v.source.is_empty()
            && !v.source.to_ascii_lowercase().ends_with(".flv");
        let mut open = true;
        let (mut ok, mut cancel, mut next, mut back) = (false, false, false, false);
        let mut browse = false;
        // Centred on the window, as legacy 5.5's wizard opens.
        let centre = ctx.content_rect().center();
        egui::Window::new("Import Video")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(centre)
            .show_modal(ctx, |ui| {
                if v.page == 0 {
                    ui.heading("Select Video");
                    ui.label("Where is your video file?");
                    ui.radio_value(&mut v.deployed, false, "On your computer:");
                    ui.add_enabled_ui(!v.deployed, |ui| {
                        ui.indent("video local", |ui| {
                            ui.horizontal(|ui| {
                                ui.label("File path:");
                                if ui.button("Browse…").clicked() {
                                    browse = true;
                                }
                            });
                            ui.label(if v.source.is_empty() {
                                "No file chosen"
                            } else {
                                v.source.as_str()
                            });
                            ui.add_enabled_ui(can_component, |ui| {
                                ui.radio_value(
                                    &mut v.component,
                                    true,
                                    "Load external video with playback component",
                                );
                            });
                            ui.radio_value(
                                &mut v.component,
                                false,
                                "Embed FLV in SWF and play in timeline",
                            );
                        });
                    });
                    ui.add_enabled_ui(can_component, |ui| {
                        ui.radio_value(
                            &mut v.deployed,
                            true,
                            "Already deployed to a web server or a streaming media server:",
                        );
                    });
                    ui.add_enabled_ui(v.deployed, |ui| {
                        ui.indent("video url", |ui| {
                            ui.horizontal(|ui| {
                                ui.label("URL:");
                                ui.text_edit_singleline(&mut v.url);
                            });
                            ui.weak(
                                "Examples: http://mydomain.com/directory/video.flv\n\
                                 rtmp://mydomain.com/directory/video.xml",
                            );
                        });
                    });
                    if embed_bad {
                        // Legacy 5.5's words; Next is disabled.
                        ui.label(
                            "You've selected an incompatible video format to embed in SWF and \
                             play in timeline. You must use an FLV file or a different \
                             deployment method.",
                        );
                    }
                    if !can_component {
                        ui.label(
                            egui::RichText::new(if as3 {
                                "The playback component needs Components/Video/FLVPlaybackAS3.swc \
                                 in the settings folder."
                            } else {
                                "The playback component needs Components/Video/FLVPlaybackAS2.swc \
                                 in the settings folder."
                            })
                            .small(),
                        );
                    }
                } else if v.page == 2 {
                    // Legacy 5.5's Finish Video Import page, its product names left out.
                    ui.heading("Finish Video Import");
                    ui.add_space(6.0);
                    let component = v.component || v.deployed;
                    if v.deployed {
                        ui.label("The video you are using is located at:");
                        ui.label(&v.url);
                    } else {
                        ui.label("The video you are using is located at:");
                        ui.label(&v.source);
                    }
                    ui.add_space(6.0);
                    if component {
                        if !v.deployed {
                            let name = std::path::Path::new(&v.source)
                                .file_name()
                                .map_or(v.source.clone(), |n| n.to_string_lossy().into_owned());
                            ui.label(
                                "The video will be located at: (relative paths are relative to \
                                 your .swf)",
                            );
                            ui.label(format!("  {name}"));
                            ui.add_space(6.0);
                        }
                        ui.label(if v.deployed {
                            "A video component will be created on the stage and configured to \
                             play the video from that address."
                        } else {
                            "A video component will be created on the stage and configured for \
                             local playback."
                        });
                        if !v.custom_skin && !v.skin.is_empty() {
                            ui.add_space(6.0);
                            ui.label(
                                "The video component uses a skin that has been copied next to \
                                 your .fla. This file will need to be deployed to your server.",
                            );
                        }
                        if !v.deployed {
                            ui.add_space(6.0);
                            ui.label(
                                "Before exporting and deploying your .swf, you may need to \
                                 update the URL in the Property Inspector to refer to the \
                                 video's final location on your web or media server.",
                            );
                        }
                    } else if v.embed.place {
                        ui.label("The video will be placed on the stage.");
                        if v.embed.expand {
                            ui.add_space(6.0);
                            ui.label(
                                "The timeline will be expanded to accommodate the playback \
                                 length.",
                            );
                        }
                    } else {
                        ui.label("The video will be added to the library.");
                    }
                    ui.add_space(8.0);
                    ui.checkbox(
                        &mut v.help_after,
                        "After importing video, view video topics in SplashCraft Help",
                    );
                } else if v.component {
                    ui.heading("Skinning");
                    ui.horizontal(|ui| {
                        ui.label("Skin:");
                        egui::ComboBox::from_id_salt("video skin")
                            .selected_text(if v.custom_skin {
                                "Custom Skin URL"
                            } else if v.skin.is_empty() {
                                "None"
                            } else {
                                v.skin.as_str()
                            })
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(!v.custom_skin && v.skin.is_empty(), "None")
                                    .clicked()
                                {
                                    v.custom_skin = false;
                                    v.skin.clear();
                                }
                                for sk in &skins {
                                    if ui
                                        .selectable_label(!v.custom_skin && v.skin == *sk, sk)
                                        .clicked()
                                    {
                                        v.custom_skin = false;
                                        v.skin = sk.clone();
                                    }
                                }
                                if ui
                                    .selectable_label(v.custom_skin, "Custom Skin URL")
                                    .clicked()
                                {
                                    v.custom_skin = true;
                                }
                            });
                        // ActionScript 2.0's skins have no colour.
                        if as3 {
                            ui.label("Color:");
                            crate::swatch_popup::rgb_button(
                                ui,
                                &mut v.color,
                                crate::swatch_popup::PLAIN,
                                None,
                            );
                        }
                    });
                    ui.add_enabled_ui(v.custom_skin, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("URL:");
                            ui.text_edit_singleline(&mut v.skin_url);
                        });
                    });
                } else {
                    ui.heading("Embedding");
                    ui.label(&v.source);
                    ui.add_space(4.0);
                    ui.label("How would you like to embed the video?");
                    ui.horizontal(|ui| {
                        ui.label("Symbol type:");
                        use ide_command::symbol::Kind;
                        let label = |k: Option<Kind>| match k {
                            None => "Embedded video",
                            Some(Kind::Graphic) => "Graphic",
                            Some(_) => "Movie clip",
                        };
                        egui::ComboBox::from_id_salt("video symbol type")
                            .selected_text(label(v.embed.symbol))
                            .show_ui(ui, |ui| {
                                for k in [None, Some(Kind::MovieClip), Some(Kind::Graphic)] {
                                    ui.selectable_value(&mut v.embed.symbol, k, label(k));
                                }
                            });
                    });
                    ui.checkbox(&mut v.embed.place, "Place instance on stage");
                    ui.add_enabled_ui(v.embed.place, |ui| {
                        ui.indent("video embed", |ui| {
                            ui.checkbox(&mut v.embed.expand, "Expand timeline if needed");
                            ui.checkbox(&mut v.embed.audio, "Include audio");
                        });
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    // Enter is Next or Finish; while Next is greyed it closes the wizard, as Cancel
                    // (legacy 5.5).
                    let mut greyed = false;
                    if v.page == 2 {
                        back = ui.button("< Back").clicked();
                        ok = ui.button("Finish").ok_clicked();
                    } else if v.page == 1 {
                        back = ui.button("< Back").clicked();
                        next = ui.button("Next >").ok_clicked();
                    } else {
                        let ready = if v.deployed {
                            !v.url.trim().is_empty()
                        } else {
                            !v.source.is_empty() && !embed_bad
                        };
                        next = ui
                            .add_enabled(ready, egui::Button::new("Next >"))
                            .ok_clicked();
                        greyed = !ready;
                    }
                    let c = ui.button("Cancel");
                    cancel = c.cancel_clicked() || (greyed && c.ok_clicked());
                });
            });
        if browse {
            self.open_import_dialog(true);
            if let Some(o) = &mut self.open {
                o.video = true;
            }
            return;
        }
        if next {
            // A deployed video is played by the component (legacy 5.5 goes on to Skinning).
            if v.deployed {
                v.component = true;
            }
            v.page += 1;
            return;
        }
        if back {
            v.page -= 1;
            return;
        }
        if ok {
            let v = self.video_import.take().expect("open");
            if v.help_after {
                self.run(ctx, Command::Help);
            }
            let Some(s) = &mut self.session else { return };
            if v.component {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let Some(swc) = flvplayback_swc(as3) else {
                        return;
                    };
                    let [r, g, b] = v.color;
                    let placed = if as3 {
                        let values = vec![
                            ("source".to_owned(), v.video().to_owned()),
                            ("skin".to_owned(), v.skin_value().to_owned()),
                            (
                                "skinBackgroundColor".to_owned(),
                                format!("#{r:02X}{g:02X}{b:02X}"),
                            ),
                            ("preview".to_owned(), "None".to_owned()),
                        ];
                        s.add_as3_component(&swc, &values, "Import Video")
                    } else {
                        // ActionScript 2.0: the v2 FLVPlayback, the video as its contentPath.
                        let values = vec![
                            ("contentPath".to_owned(), v.video().to_owned()),
                            ("skin".to_owned(), v.skin_value().to_owned()),
                        ];
                        ide_command::swc::V2Swc::read(&swc)
                            .ok_or_else(|| "FLVPlaybackAS2.swc can't be read".to_owned())
                            .and_then(|c| s.add_v2_component_with(&c, &values, "Import Video"))
                    };
                    match placed {
                        Ok(()) => {
                            // The skin goes beside the FLA (legacy 5.5: "copied next to your
                            // .fla").
                            let mut note = String::new();
                            if !v.skin.is_empty()
                                && !v.custom_skin
                                && let Some(dir) = &skin_dir
                            {
                                match s.file.as_ref().and_then(|f| f.parent()) {
                                    Some(fla_dir) => {
                                        let to = fla_dir.join(&v.skin);
                                        if !to.exists()
                                            && std::fs::copy(dir.join(&v.skin), &to).is_err()
                                        {
                                            note = format!(
                                                " (the skin couldn't be copied to {})",
                                                to.display()
                                            );
                                        }
                                    }
                                    None => {
                                        note = format!(
                                            " — save the document and copy {} next to it",
                                            v.skin
                                        );
                                    }
                                }
                            }
                            self.status =
                                format!("Imported {} with the playback component{note}", v.video());
                            self.library.invalidate();
                            self.stage.invalidate();
                        }
                        Err(e) => self.status = format!("{}: {e}", v.source),
                    }
                }
                let _ = &skin_dir;
                return;
            }
            // Centred on the visible part of the stage, as legacy 5.5 places it.
            let centre = self.stage.visible_center;
            match s.import_video(&v.source, &v.bytes, session::now(), v.embed, centre) {
                Ok(name) => {
                    self.status = format!("Imported {name}");
                    self.library.invalidate();
                    self.stage.invalidate();
                }
                Err(e) => self.status = format!("{}: {e}", v.source),
            }
        } else if cancel || !open {
            self.video_import = None;
        }
    }

    /// Video Properties on a library video: OK renames it and (Type ▸ Video) makes it a video
    /// object; Import… and Update embed an FLV at once (a step of their own, as Bitmap
    /// Properties' do); Export… saves it as an FLV.
    pub(crate) fn video_props_dialog(&mut self, ctx: &egui::Context) {
        use library_tools::VideoAnswer as V;
        let Some(d) = &mut self.video_props else {
            return;
        };
        match library_tools::video_dialog(ctx, d) {
            V::Open => {}
            V::Cancel => self.video_props = None,
            V::Ok(name, embedded) => {
                let item = d.item.clone();
                if let Some(s) = &mut self.session {
                    match s.video_properties(&item, &name, embedded) {
                        Ok(()) => {
                            self.video_props = None;
                            self.library.invalidate();
                            self.stage.invalidate();
                        }
                        // Stays open to fix the name.
                        Err(e) => self.status = e,
                    }
                }
            }
            V::Update => {
                let item = d.item.clone();
                let Some(s) = &mut self.session else { return };
                match s.item_source(&item) {
                    #[cfg(not(target_arch = "wasm32"))]
                    Some(src) => {
                        let r = std::fs::read(&src)
                            .map_err(|e| format!("{src}: {e}"))
                            .and_then(|b| {
                                // Its path as the item has it.
                                let path = s
                                    .doc
                                    .dom
                                    .media
                                    .iter()
                                    .flat_map(|l| l.iter())
                                    .find(|m| m.name.as_deref() == Some(item.as_str()))
                                    .and_then(|m| m.source_external_filepath.clone())
                                    .unwrap_or(src.clone());
                                s.reembed_video(&item, &path, &b)
                            });
                        match r {
                            Ok(()) => {
                                if let Some(n) = library_tools::VideoDialog::new(&s.doc, &item) {
                                    let name = d.name.clone();
                                    *d = n;
                                    d.name = name;
                                }
                                self.library.invalidate();
                                self.stage.invalidate();
                            }
                            Err(e) => self.status = e,
                        }
                    }
                    _ => self.status = format!("{item} has no source file"),
                }
            }
            V::Import => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let item = d.item.clone();
                    self.open = Some(OpenDialog {
                        import: Some(false),
                        library: Some(file_dialog::LibraryFile::ReplaceVideo(item)),
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
            }
            V::Export => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let item = d.item.clone();
                    let leaf = item.rsplit('/').next().unwrap_or(&item);
                    let stem = leaf.strip_suffix(".flv").unwrap_or(leaf);
                    self.open = Some(OpenDialog {
                        save: Some(format!("{stem}.flv")),
                        library: Some(file_dialog::LibraryFile::ExportFlv(item)),
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
            }
        }
    }

    /// An FLVPlayback stage menu item on the selected instance.
    pub(crate) fn video_command(&mut self, ctx: &egui::Context, v: flv_stage::VideoAct) {
        use flv_stage::VideoAct as V;
        let Some(s) = &mut self.session else { return };
        let Some(path) = s.selected_flv() else {
            return;
        };
        match v {
            V::Play => s.flv.play(&path),
            V::Pause => s.flv.pause(&path),
            V::Rewind => s.flv.rewind(&path),
            V::Preview => s.flv.toggle_preview(&path),
            V::AddCuePoint => {
                use ide_command::cue_points as cp;
                let r = s
                    .cue_target()
                    .ok_or_else(String::new)
                    .and_then(|(_, _, mut list)| {
                        cp::insert(
                            &mut list,
                            cp::CuePoint {
                                time: s.flv.cue_time(&path),
                                name: "New Cue Point".into(),
                                kind: cp::Kind::ActionScript,
                                disabled: false,
                                params: Vec::new(),
                            },
                        );
                        s.set_cue_points(&list)
                    });
                if let Err(e) = r {
                    self.status = e;
                }
            }
            V::SetSource => {
                if let Some(p) = ide_command::component::params(&s.doc, &path)
                    .and_then(|ps| ps.into_iter().find(|p| p.kind == "Video Content Path"))
                {
                    properties::open_content_path(ctx, &p.name, &p.value);
                }
            }
            V::ExportFrame => {
                let fla = s.file.clone();
                let Some(png) = s.flv.frame_png(&s.doc, &path, fla.as_deref()) else {
                    return;
                };
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.open = Some(OpenDialog {
                        frame_png: Some(png),
                        save: Some("untitled".into()),
                        ..OpenDialog::at(self.dialog_dir())
                    });
                }
                #[cfg(target_arch = "wasm32")]
                let _ = png;
            }
        }
    }
}
