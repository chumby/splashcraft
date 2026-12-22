//! Screenshots of the program itself, for tests.

use crate::*;

impl App {
    /// Development aid: with `SPLASHCRAFT_SHOT=out.ppm` set, take a screenshot of the window
    /// once loading has settled (after `SPLASHCRAFT_SHOT_FRAMES`, default 60, frames), write it
    /// as a PPM and quit. `SPLASHCRAFT_SHOT_EDIT=<symbol>` first enters that symbol and shows
    /// the Library; `SPLASHCRAFT_SHOT_TAB=<n>` shows right-hand tab `n` (3: Color);
    /// `SPLASHCRAFT_SHOT_FILL=linear|radial` starts with a three-stop gradient fill;
    /// `SPLASHCRAFT_SHOT_GT=x,y` picks the fill at stage point (x, y) with Gradient Transform;
    /// `SPLASHCRAFT_SHOT_SUBSEL=x,y` shows the frame's first shape with Subselection, the
    /// anchor nearest (x, y) selected; `SPLASHCRAFT_SHOT_FRAMES_SEL=l0,l1,f0,f1` selects frame
    /// cells (layers l0..=l1, frames f0..f1); `SPLASHCRAFT_SHOT_TEXT=x,y,text` types a new
    /// 24 pt field there (`|` a line break), its last 4 characters selected;
    /// `SPLASHCRAFT_SHOT_INPLACE=<n>` edits element `n` of the
    /// first scene's top layer in place; `SPLASHCRAFT_SHOT_ONION=<frame>,on|outlines|multiple`
    /// goes to that frame with onion skinning; `SPLASHCRAFT_SHOT_TEST=1|embed` starts Test
    /// Movie at frame 20; `SPLASHCRAFT_SHOT_SOUND=envelope|<sound name>` opens Edit Envelope
    /// on the top layer's first keyframe, or that sound's Sound Properties (and selects it in
    /// the Library); `SPLASHCRAFT_SHOT_IMPORT=<file>` imports a file to the stage (an SVG,
    /// image or sound) at frame 5; `SPLASHCRAFT_SHOT_CLOSE=1` closes a changed document (the
    /// save prompt) at frame 4; `SPLASHCRAFT_SHOT_SELECT=1` selects everything on the frame and
    /// shows Properties (frame 3); `SPLASHCRAFT_SHOT_NEW=general|templates|template` opens
    /// File ▸ New…'s dialog (frame 4); `SPLASHCRAFT_SHOT_EASE=1|point` opens Edit Easing
    /// on the top layer's first keyframe (frame 3); `SPLASHCRAFT_SHOT_SWFPANEL=<file>` opens
    /// that Window SWF panel (frame 3); `SPLASHCRAFT_SHOT_PREFS=<category>` opens Preferences
    /// on that category (frame 4); `SPLASHCRAFT_SHOT_PICK=instance|text|shape|all[:symbol]`
    /// selects those elements (a shape as its parts) and shows Properties (frame 3).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn self_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = std::env::var_os("SPLASHCRAFT_SHOT") else {
            return;
        };
        self.frames += 1;
        if self.frames == 2
            && let Ok(name) = std::env::var("SPLASHCRAFT_SHOT_EDIT")
            && let Some(s) = &mut self.session
        {
            s.selected_item = Some(name.clone());
            s.edit_symbol(&name);
            self.request_panel(1);
        }
        // SPLASHCRAFT_SHOT_PICK=<instance|text|shape|all>[:<symbol>]: those elements of the
        // frame selected, Properties shown.
        if self.frames == 3
            && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_PICK")
            && let Some(s) = &mut self.session
        {
            let (kind, symbol) = v.split_once(':').unwrap_or((v.as_str(), ""));
            s.select_all();
            let keep: Vec<_> = s
                .selection
                .iter()
                .copied()
                .filter(|er| {
                    use ide_model::PageElement as E;
                    match ide_command::element(&s.doc, &s.path(*er)) {
                        Some(E::SymbolInstance(i)) => {
                            matches!(kind, "instance" | "all")
                                && (symbol.is_empty()
                                    || i.library_item_name.as_deref() == Some(symbol))
                        }
                        Some(E::Text(_)) => matches!(kind, "text" | "all"),
                        Some(E::Shape(_)) => matches!(kind, "shape" | "all"),
                        Some(_) => kind == "all",
                        None => false,
                    }
                })
                .collect();
            s.selection = keep;
            // A raw shape as the Selection tool takes it: its parts (a double-click's: the
            // fill at its centre with its strokes).
            if kind == "shape"
                && let Some(b) = s.selection_bounds()
                && let Some(frame) = s.draw_frame()
                && let Some(map) = ide_command::merge_map(&s.doc, &frame)
            {
                let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
                let c = ((b[0] + b[2]) / 2.0 * k, (b[1] + b[3]) / 2.0 * k);
                if let Some(p) = ide_geom::select::pick_all(&map, c, 2.0 * k) {
                    s.selection.clear();
                    s.parts = vec![(frame, p)];
                }
            }
            self.stage.invalidate();
            self.request_panel(0);
        }
        // SPLASHCRAFT_SHOT_PROPS=<symbol>: Symbol Properties on it, Advanced shown.
        if self.frames == 2
            && let Ok(name) = std::env::var("SPLASHCRAFT_SHOT_PROPS")
        {
            self.convert_advanced = true;
            self.run(ctx, Command::SymbolProperties(name));
        }
        // SPLASHCRAFT_SHOT_IMPORT=<file>: imported to the stage (as File ▸ Import does).
        if self.frames == 5
            && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_IMPORT")
            && let Ok(bytes) = std::fs::read(&v)
        {
            let name = std::path::Path::new(&v)
                .file_name()
                .map_or(v.clone(), |n| n.to_string_lossy().into_owned());
            self.import_image(&name, &bytes, true);
            eprintln!("import: {}", self.status);
        }
        if self.frames == 3
            && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_SOUND")
            && let Some(s) = &mut self.session
        {
            if v == "envelope" {
                s.open_envelope = Some((0, 0));
            } else {
                s.selected_item = Some(v.clone());
                self.sound_props = sound::SoundPropsDialog::new(&s.doc, &v);
                self.request_panel(1);
            }
        }
        // SPLASHCRAFT_SHOT_SWFPANEL=<file>: that Window SWF panel opened (frame 3).
        if self.frames == 3
            && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_SWFPANEL")
        {
            self.panels_hidden = false;
            self.show_pane(ctx, dock::Pane::Swf(v));
        }
        // SPLASHCRAFT_SHOT_EASE=1|point: Edit Easing on the top layer's first keyframe (with
        // `point`, a point added in the middle of the curve and selected).
        if self.frames == 3
            && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_EASE")
            && let Some(s) = &mut self.session
        {
            s.selected_layer = Some(0);
            s.frame_sel = Some(session::FrameSel {
                layers: (0, 0),
                frames: (0, 1),
            });
            self.ease_dialog = ease_dialog::EaseDialog::new(s, 0, 0);
            if v == "point"
                && let Some(d) = &mut self.ease_dialog
            {
                d.demo_point();
            }
            self.request_panel(0);
        }
        // SPLASHCRAFT_SHOT_ACTIONS=<instance name>|frame: the Actions panel shown with that
        // instance selected (or nothing: the frame's script).
        if self.frames == 3
            && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_ACTIONS")
            && let Some(s) = &mut self.session
        {
            s.select_all();
            let keep: Vec<_> = s
                .selection
                .iter()
                .copied()
                .filter(|er| {
                    matches!(ide_command::element(&s.doc, &s.path(*er)),
                        Some(ide_model::PageElement::SymbolInstance(i)) if i.name.as_deref() == Some(v.as_str()))
                })
                .collect();
            s.selection = keep;
            self.stage.invalidate();
            self.request_panel(16);
        }
        // SPLASHCRAFT_SHOT_SELECT=1: everything on the frame selected, Properties shown.
        if self.frames == 3
            && std::env::var_os("SPLASHCRAFT_SHOT_SELECT").is_some()
            && let Some(s) = &mut self.session
        {
            s.select_all();
            self.stage.invalidate();
            self.request_panel(0);
        }
        // SPLASHCRAFT_SHOT_CLOSE=1: File ▸ Close on a changed document (the save prompt).
        if self.frames == 4
            && std::env::var_os("SPLASHCRAFT_SHOT_CLOSE").is_some()
            && let Some(s) = &mut self.session
        {
            s.dirty = true;
            self.run(ctx, Command::Close);
        }
        // SPLASHCRAFT_SHOT_FRAMEVIEW=w[,short][,untinted]: frame view width w (0 Tiny … 4
        // Large); a keyframe labelled "intro" over frames 1–10, one labelled "a" over 11–20
        // (frame 4).
        if self.frames == 4
            && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_FRAMEVIEW")
            && let Some(s) = &mut self.session
        {
            use ide_command::frames::{LabelType, Op};
            let mut parts = v.split(',');
            s.frame_view.width = parts.next().and_then(|w| w.parse().ok()).unwrap_or(2);
            for p in parts {
                match p {
                    "short" => s.frame_view.short = true,
                    "untinted" => s.frame_view.tinted = false,
                    _ => {}
                }
            }
            let sel = session::FrameSel {
                layers: (0, 0),
                frames: (0, 1),
            };
            for op in [
                Op::InsertFrames { n: 9, at: 0 },
                Op::Label(0, Some(("intro".into(), LabelType::Name))),
                Op::InsertKeyframe(10),
                Op::InsertFrames { n: 9, at: 10 },
                Op::Label(10, Some(("a".into(), LabelType::Name))),
            ] {
                let _ = s.frames_op("shot", sel, &op);
            }
        }
        // SPLASHCRAFT_SHOT_DOCSET=u: ruler units u (RULER_UNITS index) and Auto-Save on,
        // rulers shown, Modify ▸ Document open (frame 4).
        if self.frames == 4
            && let Some(u) = std::env::var("SPLASHCRAFT_SHOT_DOCSET")
                .ok()
                .and_then(|n| n.parse::<usize>().ok())
            && let Some(s) = &mut self.session
        {
            let _ = s.edit(
                "Document Settings",
                ide_command::Command::SetDocument(ide_command::DocumentSettings {
                    ruler_units: u,
                    auto_save: true,
                    auto_save_minutes: 5,
                    ..ide_command::DocumentSettings::of(&s.doc.dom)
                }),
            );
            self.run(ctx, Command::ToggleView(ViewToggle::Rulers));
            self.run(ctx, Command::DocumentSettings);
        }
        // SPLASHCRAFT_SHOT_TABS=n: n more new documents at frame 4 (the second one changed),
        // the second one active.
        if self.frames == 4
            && let Some(n) = std::env::var("SPLASHCRAFT_SHOT_TABS")
                .ok()
                .and_then(|n| n.parse::<usize>().ok())
        {
            for _ in 0..n {
                self.run(ctx, Command::New);
            }
            self.run(ctx, Command::SwitchDocument(1));
            if let Some(s) = &mut self.session {
                s.dirty = true;
            }
        }
        // SPLASHCRAFT_SHOT_NEW=general|templates|template: File ▸ New…'s dialog on that tab
        // (`template`: Templates with the fourth Advertising template chosen) at frame 4.
        if self.frames == 4
            && let Some(tab) = std::env::var_os("SPLASHCRAFT_SHOT_NEW")
        {
            let mut d = new_document::NewDocDialog::new();
            if tab != "general" {
                d.show_templates();
            }
            if tab == "template" {
                d.pick_template(0, 3);
            }
            self.new_doc = Some(d);
        }
        // SPLASHCRAFT_SHOT_PREFS=<category>: Edit ▸ Preferences… on that category at frame 4.
        if self.frames == 4
            && let Ok(page) = std::env::var("SPLASHCRAFT_SHOT_PREFS")
        {
            let mut d = prefs::PrefsDialog::new(&self.prefs).with_fonts(self.fonts.clone());
            d.show_page(&page);
            self.prefs_dialog = Some(d);
        }
        // SPLASHCRAFT_SHOT_TEST=1 starts Test Movie at frame 20 (`embed`: its window inside
        // the app's, as in the browser, so the screenshot shows it).
        if self.frames == 20
            && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_TEST")
        {
            if v == "embed" {
                ctx.set_embed_viewports(true);
            }
            self.test_movie(ctx);
        }
        // `again`: once more at frame 200, its window still open.
        if self.frames == 200 && std::env::var("SPLASHCRAFT_SHOT_TEST").is_ok_and(|v| v == "again")
        {
            self.test_movie(ctx);
        }
        // SPLASHCRAFT_SHOT_NEWWINDOW=n: Edit in New Window on element n of the first layer.
        if self.frames == 2
            && let Some(n) = std::env::var("SPLASHCRAFT_SHOT_NEWWINDOW")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
            && let Some(s) = &mut self.session
        {
            s.selection = vec![ide_render::ElementRef {
                layer: 0,
                keyframe: 0,
                element: n,
            }];
            self.run(ctx, Command::EditInNewWindow(None));
        }
        if self.frames == 2 {
            if let (Some(n), Some(s)) = (
                std::env::var("SPLASHCRAFT_SHOT_INPLACE")
                    .ok()
                    .and_then(|v| v.parse().ok()),
                &mut self.session,
            ) {
                s.edit_in_place(ide_render::ElementRef {
                    layer: 0,
                    keyframe: 0,
                    element: n,
                });
            }
            if let (Ok(v), Some(s)) = (std::env::var("SPLASHCRAFT_SHOT_ONION"), &mut self.session)
                && let Some((f, mode)) = v.split_once(',')
                && let Ok(f) = f.parse()
            {
                s.set_frame(f);
                match mode {
                    "outlines" => s.onion.outlines = true,
                    "multiple" => s.onion.multiple = true,
                    _ => s.onion.on = true,
                }
            }
            // SPLASHCRAFT_SHOT_FRAME=n, SPLASHCRAFT_SHOT_SELECT=layer,keyframe,element,
            // SPLASHCRAFT_SHOT_BOTTOM=tab (0 Timeline … 3 Motion Editor).
            if let (Some(f), Some(s)) = (
                std::env::var("SPLASHCRAFT_SHOT_FRAME")
                    .ok()
                    .and_then(|v| v.parse().ok()),
                &mut self.session,
            ) {
                s.set_frame(f);
            }
            if let (Ok(v), Some(s)) = (std::env::var("SPLASHCRAFT_SHOT_SELECT"), &mut self.session)
            {
                let n: Vec<usize> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if let [layer, keyframe, element] = n[..] {
                    s.selection = vec![ide_render::ElementRef {
                        layer,
                        keyframe,
                        element,
                    }];
                    s.selected_layer = Some(layer);
                }
            }
            if let Some(t) = std::env::var("SPLASHCRAFT_SHOT_BOTTOM")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
            {
                let pane = match t {
                    0 => dock::Pane::Timeline,
                    1 => dock::Pane::Output,
                    2 => dock::Pane::CompilerErrors,
                    _ => dock::Pane::MotionEditor,
                };
                self.show_request = Some(pane);
            }
            // A workspace by name (screenshots don't change the saved arrangement).
            self.persist = false;
            if std::env::var("SPLASHCRAFT_SHOT_ICONS").is_ok() {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("icon-gallery"), true));
            }
            if std::env::var("SPLASHCRAFT_SHOT_CURSORS").is_ok() {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("cursor-gallery"), true));
            }
            if let Ok(w) = std::env::var("SPLASHCRAFT_SHOT_WORKSPACE") {
                let ctx = ctx.clone();
                self.set_workspace(&ctx, &w, true);
            }
            if let Some(tab) = std::env::var("SPLASHCRAFT_SHOT_TAB")
                .ok()
                .and_then(|v| v.parse().ok())
            {
                self.request_panel(tab);
            }
            if let (Ok(v), Some(s)) = (std::env::var("SPLASHCRAFT_SHOT_TEXT"), &mut self.session)
                && let [x, y, text] = v.splitn(3, ',').collect::<Vec<_>>()[..]
                && let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>())
            {
                s.tool = session::Tool::Text;
                s.text_tool.attrs.size = Some(24.0);
                if let Some(f) = &mut s.fill {
                    f.color = "#000000".into();
                }
                if s.text_new((x, y), None).is_ok() {
                    s.text_type(&text.replace('|', "\r"));
                    let n = text.chars().count();
                    s.text_caret(n.saturating_sub(4), true);
                }
            }
            if let (Ok(v), Some(s)) = (
                std::env::var("SPLASHCRAFT_SHOT_FRAMES_SEL"),
                &mut self.session,
            ) {
                let n: Vec<u32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                if let [l0, l1, f0, f1] = n[..] {
                    s.select_frames((l0 as usize, l1 as usize), (f0, f1));
                }
            }
            if let (Ok(at), Some(s)) = (std::env::var("SPLASHCRAFT_SHOT_SUBSEL"), &mut self.session)
                && let Some((x, y)) = at.split_once(',')
                && let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>())
            {
                s.tool = session::Tool::Subselection;
                let path = s.path(ide_render::ElementRef {
                    layer: 0,
                    keyframe: 0,
                    element: 0,
                });
                if let Some((m, em)) = ide_command::shape_map(&s.doc, &path) {
                    let v = ide_geom::select::vertex_at(&m, stage::to_local(em, (x, y)), f64::MAX);
                    s.subsel = Some((path, v));
                }
            }
            if let (Ok(at), Some(s)) = (std::env::var("SPLASHCRAFT_SHOT_GT"), &mut self.session)
                && let Some((x, y)) = at.split_once(',')
                && let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>())
            {
                s.tool = session::Tool::GradientTransform;
                s.gradient_target = (0..64).find_map(|i| {
                    let path = s.path(ide_render::ElementRef {
                        layer: 0,
                        keyframe: 0,
                        element: i,
                    });
                    ide_command::fill_frame_at(&s.doc, &path, (x, y)).map(|(k, _)| (path, k))
                });
            }
            if let (Ok(kind), Some(s)) = (std::env::var("SPLASHCRAFT_SHOT_FILL"), &mut self.session)
            {
                let mut g =
                    ide_geom::xfl::GradientPaint::two(kind == "radial", "#FF0000", "#0000FF");
                g.stops.insert(1, (0.4, "#FFFF00".into(), 0.5));
                s.fill = Some(ide_geom::xfl::Paint {
                    pattern: Some(ide_geom::xfl::Pattern::Gradient(g)),
                    ..ide_geom::xfl::Paint::solid("#FF0000")
                });
            }
        }
        let after: u64 = std::env::var("SPLASHCRAFT_SHOT_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(60);
        if self.frames == after {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint();
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                // Not a colour pop-up's sampling shot (those carry data).
                egui::Event::Screenshot {
                    image, user_data, ..
                } if user_data.data.is_none() => Some(Arc::clone(image)),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            for p in &img.pixels {
                out.extend_from_slice(&[p.r(), p.g(), p.b()]);
            }
            if let Err(e) = crate::write_file(&path, out) {
                log::error!("screenshot: {e}");
            }
            self.quit_ok = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
