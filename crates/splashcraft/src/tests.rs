//! Tests of `lib.rs`.

use super::*;

/// Swap Colors / a stroke swatch with a primitive selected: only its stroke colour changes; a new
/// weight still applies whole.
#[test]
fn toolbar_stroke_colour_keeps_the_weight() {
    use ide_command::restyle::Change;
    use ide_geom::xfl::{Paint, Pen};
    let pen = |c: &str, w: f64| Pen {
        paint: Paint {
            color: c.into(),
            alpha: 1.0,
            pattern: None,
        },
        weight: w,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    };
    let own = Some(pen("#000000", 8.0));
    let (b, a) = (Some(pen("#0000FF", 1.0)), Some(pen("#00FF00", 1.0)));
    assert_eq!(
        super::stroke_change(&b, &a, own.clone()),
        Change::Set(pen("#00FF00", 8.0))
    );
    let a = Some(pen("#0000FF", 2.0));
    assert_eq!(
        super::stroke_change(&b, &a, own.clone()),
        Change::Set(pen("#0000FF", 2.0))
    );
    assert_eq!(super::stroke_change(&b, &b, own.clone()), Change::Keep);
    assert_eq!(super::stroke_change(&b, &None, own), Change::Clear);
    assert_eq!(
        super::stroke_change(&None, &a, None),
        Change::Set(pen("#0000FF", 2.0))
    );
}

/// The menus stay short: no menu or submenu has more than 18 rows (the Modify menu had
/// grown past the default window's height), and every item name is unique.
#[test]
fn menus_fit() {
    for (title, items) in MENUS {
        let mut prefixes = vec![String::new()];
        let mut names = std::collections::HashSet::new();
        while let Some(prefix) = prefixes.pop() {
            let mut heads: Vec<&str> = Vec::new();
            let mut rows = 0;
            for item in *items {
                let Some(rest) = item.strip_prefix(prefix.as_str()) else {
                    continue;
                };
                match rest.split_once(" ▸ ") {
                    Some((h, _)) if !heads.contains(&h) => {
                        heads.push(h);
                        rows += 1;
                        prefixes.push(format!("{prefix}{h} ▸ "));
                    }
                    Some(_) => {}
                    None => rows += 1,
                }
                if !rest.ends_with('-') && !rest.contains(" ▸ ") {
                    assert!(names.insert(*item), "{title}: {item} twice");
                }
            }
            // Legacy 5.5's File with a document open has 26 rows; our Edit has 27 with the Mac app
            // menu's Customize Tools Panel, Font Mapping and Keyboard Shortcuts at its end, as
            // Windows has them. Window is flat as legacy 5.5's, which has 34 rows.
            let most = if *title == "Window" && prefix.is_empty() {
                34
            } else {
                28
            };
            assert!(rows <= most, "{title} {prefix}: {rows} rows");
        }
    }
}

/// Swatch files through the Swatches panel's menu: Save Colors writes the document's
/// swatches, Replace Colors and Add Colors read them back (one undoable step each), a
/// Color Table keeps solids only, Clear Colors leaves black and white.
/// The Project panel: Publish Project publishes what is there and tells what isn't; a new
/// FLA goes over a file only when asked to, and not over an open document; Export SWF
/// closes the document it opened.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn project_panel_acts() {
    use project_panel::Act;
    let dir = std::env::temp_dir().join(format!("splashcraft-proj-acts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let (a, b) = (dir.join("a.fla"), dir.join("b.fla"));
    let player = project_default_player();
    app.create_fla(&a, player, 3, false, false).unwrap();
    std::fs::write(&b, "not yet a document").unwrap();
    assert!(app.create_fla(&b, player, 3, false, false).is_err());
    app.create_fla(&b, player, 3, false, true).unwrap();
    assert!(session::load_path(&b).is_ok());
    let gone = dir.join("gone.fla");
    app.project_act(&ctx, Act::PublishProject(vec![a.clone(), gone, b.clone()]));
    assert!(dir.join("a.swf").is_file() && dir.join("b.swf").is_file());
    assert!(app.project.shows_message("gone.fla"));
    // Export SWF, cancelled.
    let n = app.doc_count();
    app.project_act(&ctx, Act::ExportSwf(a.clone()));
    assert_eq!(app.doc_count(), n + 1);
    assert!(app.open.is_some());
    app.project_export_done(&ctx);
    assert_eq!(app.doc_count(), n + 1);
    app.open = None;
    app.project_export_done(&ctx);
    assert_eq!(app.doc_count(), n);
    // Open before: it stays open, and isn't written over.
    app.open_path(&a);
    app.project_act(&ctx, Act::ExportSwf(a.clone()));
    app.open = None;
    app.project_export_done(&ctx);
    assert_eq!(app.doc_count(), n + 1);
    assert!(app.create_fla(&a, player, 3, false, true).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Compile to Assembly from the Scripts panel, and a movie opened in it: each a new tab
/// of `.avm1`/`.avm2` assembly that checks clean (it assembles), the source as comments.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn scripts_compile_to_assembly() {
    let dir = std::env::temp_dir().join(format!("splashcraft-asm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pkg")).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let class = dir.join("pkg/Thing.as");
    let text = "class pkg.Thing {\n  function hello() {\n    trace(\"hi\");\n  }\n}\n";
    app.file_assembly(&ctx, &class, text);
    let (name, lang, asm) = app.scripts.active_tab().expect("a tab");
    assert_eq!(
        (name.as_str(), lang),
        ("Thing.avm1", ide_lsp::Language::Avm1),
        "{}",
        app.status
    );
    assert!(asm.contains("; 3: trace(\"hi\");"), "{asm}");
    assert!(ide_lsp::check(lang, &name, &asm).is_empty());
    let as3 = dir.join("pkg/Other.as");
    let text3 = "package pkg {\n  public class Other {\n    public function go():int { return 4; }\n  }\n}\n";
    app.file_assembly(&ctx, &as3, text3);
    let (name, lang, asm) = app.scripts.active_tab().expect("a tab");
    assert_eq!(
        (name.as_str(), lang),
        ("Other.avm2", ide_lsp::Language::Avm2),
        "{}",
        app.status
    );
    assert!(
        asm.contains("; 3: public function go():int { return 4; }"),
        "{asm}"
    );
    assert!(ide_lsp::check(lang, &name, &asm).is_empty());
    // A broken edit is an error at its line.
    let bad = asm.replacen("returnvalue", "returnvalu", 1);
    let d = ide_lsp::check(lang, &name, &bad);
    assert_eq!(d.len(), 1);
    assert_eq!(
        bad.lines().nth(d[0].start.line as usize).map(str::trim),
        Some("returnvalu")
    );
    // An error in the script: Compiler Errors, no tab.
    let tabs = app.scripts.tab_count();
    app.file_assembly(&ctx, &class, "class pkg.Thing { function ( }");
    assert_eq!(app.scripts.tab_count(), tabs);
    // A movie opens as its assembly.
    let swf = dir.join("m.swf");
    // SWF 8, no stage size, 12 fps, one frame: DoAction (stop), ShowFrame, End.
    let mut m = b"FWS\x08\0\0\0\0\x00\x00\x0c\x01\x00".to_vec();
    m.extend_from_slice(&[
        0x02 | (12 << 6) as u8,
        (12 >> 2) as u8,
        0x07,
        0x00,
        0x40,
        0x00,
        0x00,
        0x00,
    ]);
    let len = m.len() as u32;
    m[4..8].copy_from_slice(&len.to_le_bytes());
    std::fs::write(&swf, m).unwrap();
    app.scripts.open(&swf);
    let (name, lang, asm) = app.scripts.active_tab().expect("a tab");
    assert_eq!((name.as_str(), lang), ("m.avm1", ide_lsp::Language::Avm1));
    assert!(asm.contains(".doaction frame=1"), "{asm}");
    // Decompile: the listing as ActionScript 1.0, in a new tab.
    let tabs = app.scripts.tab_count();
    app.scripts.decompile(tabs - 1);
    assert_eq!(app.scripts.tab_count(), tabs + 1);
    let (dname, dlang, src) = app.scripts.active_tab().expect("a tab");
    assert_eq!(
        (dname.as_str(), dlang),
        ("m.decompiled.as", ide_lsp::Language::As2)
    );
    assert!(src.contains("// .doaction frame=1\nstop();\n"), "{src}");
    app.scripts.close_active();
    // Test Assembly: into the movie it came from, then played.
    let changed = asm.replacen("  Stop\n", "  Play\n", 1);
    app.test_assembly(&ctx, None, &name, ide_asm::Kind::Avm1, &changed);
    let (shown, swf, _) = app.open_swf.take().expect("a movie to play");
    assert_eq!(shown, "m.swf", "{}", app.status);
    let places = ide_asm::swf::places(&swf).unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!(places[0].bytes, [0x06, 0x00]);
    // Save SWF: the same movie, in the file chosen.
    let saved = dir.join("saved.swf");
    app.scripts_acts.push(scripts_panel::Act::SaveSwf(
        None,
        name.clone(),
        ide_asm::Kind::Avm1,
        changed.clone(),
    ));
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.files_scripts_frame(ui.ctx())
    });
    out.textures_delta.clear();
    assert!(
        matches!(&app.scripts_browse, Some((_, scripts_panel::BrowseFor::SaveSwf(n))) if n == "m.swf"),
        "{}",
        app.status
    );
    app.scripts_browse = None;
    app.save_assembled(&saved);
    assert_eq!(std::fs::read(&saved).unwrap(), swf);
    // An error is named by its line.
    app.test_assembly(
        &ctx,
        None,
        &name,
        ide_asm::Kind::Avm1,
        &asm.replacen("Stop", "Stopp", 1),
    );
    assert!(
        app.open_swf.is_none() && app.status.contains("line"),
        "{}",
        app.status
    );
    // The class's listing: into the document's movie with the class in it (as saved, when
    // it isn't open).
    app.file_assembly(&ctx, &as3, text3);
    let (name, _, asm) = app.scripts.active_tab().expect("a tab");
    app.test_assembly(&ctx, None, &name, ide_asm::Kind::Avm2, &asm);
    assert!(
        app.open_swf.is_none() && app.status.contains("isn't there"),
        "{}",
        app.status
    );
    std::fs::write(&as3, text3).unwrap();
    let (name, _, asm) = app.scripts.active_tab().expect("a tab");
    app.test_assembly(
        &ctx,
        None,
        &name,
        ide_asm::Kind::Avm2,
        &asm.replacen("pushbyte 4", "pushbyte 6", 1),
    );
    assert!(app.open_swf.take().is_some(), "{}", app.status);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn swatch_files() {
    use ide_command::swatches;
    let dir = std::env::temp_dir().join(format!("splashcraft-swatches-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = || swatches::defaults();
    let clr = dir.join("mine.clr");
    app.swatch_file(color::SwatchMenu::Save, &clr);
    app.swatch_file(color::SwatchMenu::Save, &dir.join("mine.act"));
    assert!(app.status.starts_with("Saved colours"), "{}", app.status);
    app.swatch_menu(color::SwatchMenu::Clear);
    let doc = |app: &App| swatches::of(&app.session.as_ref().unwrap().doc);
    assert_eq!(doc(&app).solids.len(), 2);
    assert!(doc(&app).gradients.is_empty());
    app.swatch_file(color::SwatchMenu::Replace, &clr);
    assert_eq!(doc(&app), s());
    app.swatch_file(color::SwatchMenu::Add, &dir.join("mine.act"));
    // A Color Table brings each of its colours once (its padding is black).
    let mut unique: Vec<String> = Vec::new();
    for (c, _) in s().solids {
        if !unique.contains(&c) {
            unique.push(c);
        }
    }
    assert_eq!(doc(&app).solids.len(), s().solids.len() + unique.len());
    assert_eq!(doc(&app).gradients.len(), s().gradients.len());
    app.session.as_mut().unwrap().undo();
    assert_eq!(doc(&app), s());
    // Replacing from a Color Table keeps the gradients (it has none).
    app.swatch_file(color::SwatchMenu::Replace, &dir.join("mine.act"));
    assert_eq!(doc(&app).gradients, s().gradients);
    assert_eq!(doc(&app).solids.len(), unique.len());
    app.session.as_mut().unwrap().undo();
    app.swatch_file(color::SwatchMenu::Replace, &dir.join("missing.clr"));
    assert!(app.status.contains("missing.clr"), "{}", app.status);
    assert_eq!(doc(&app), s());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Text and pictures of other programs pasted as legacy 5.5 does.
#[test]
fn outside_paste_as_legacy() {
    use ide_model::PageElement as E;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let doc = ide_model::Document::new_blank("t.fla");
    app.set_document("t.fla".into(), doc);
    app.stage.visible_center = Some((275.0, 200.0));
    // A paste command in a frame that brought the platform's paste event.
    let paste = |app: &mut App, text: &str, center: bool| {
        let input = egui::RawInput {
            events: vec![egui::Event::Paste(text.into())],
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.run(ui.ctx(), Command::Paste(center)));
        out.textures_delta.clear();
    };
    let elements = |app: &App| -> Vec<E> {
        let s = app.session.as_ref().unwrap();
        let l = s.timeline().unwrap().layers.as_ref().unwrap();
        let f = l.iter().next().unwrap().frames.as_ref().unwrap();
        let f = f.iter().next().unwrap();
        f.elements.iter().flat_map(|l| l.iter()).cloned().collect()
    };
    let steps = |app: &App| app.session.as_ref().unwrap().history.done().len();
    let fox = "The quick brown fox jumps over the lazy dog. ".repeat(8);
    for (k, (text, lines)) in [
        ("Hi", 1.0),
        ("a\nb\nc\nd\ne\nf", 6.0),
        ("Hello world\r\nsecond line\n", 3.0),
        (fox.as_str(), 0.0),
    ]
    .into_iter()
    .enumerate()
    {
        paste(&mut app, text, true);
        assert_eq!(steps(&app), k + 1, "{text}: one step");
        let els = elements(&app);
        let Some(E::Text(t)) = els.last() else {
            panic!("{text}: {els:?}");
        };
        assert_eq!(t.kind, "DOMStaticText");
        assert_eq!((t.width, t.auto_expand), (Some(144.0), None), "{text}");
        assert_eq!(t.is_selectable, Some(false));
        let h = t.height.unwrap();
        if lines > 0.0 {
            assert!(
                (h - (14.0 * lines - 2.0)).abs() < 3.0 * lines,
                "{text}: {h}"
            );
        }
        let m = ide_command::element_matrix(els.last().unwrap()).unwrap();
        assert!((m[4] - 203.0).abs() < 0.11, "{text}: {m:?}");
        assert!((m[5] + h / 2.0 - 200.0).abs() < 0.11, "{text}: {m:?} {h}");
        let run = t.text_runs.as_ref().unwrap().iter().next().unwrap();
        let a = run
            .text_attrs
            .as_ref()
            .unwrap()
            .value
            .iter()
            .next()
            .unwrap();
        assert_eq!((a.size, a.bitmap_size, &a.fill_color), (None, None, &None));
        assert_eq!(app.session.as_ref().unwrap().selection.len(), 1);
    }
    let chars = |e: &E| match e {
        E::Text(t) => (ide_command::text::chars(t).iter()).map(|c| c.0).collect(),
        _ => String::new(),
    };
    assert_eq!(chars(&elements(&app)[2]), "Hello world\rsecond line\r");

    // Not in place; and SplashCraft's own clip is told from text by what Copy leaves there.
    let n = steps(&app);
    paste(&mut app, "in place", false);
    assert_eq!(steps(&app), n);
    app.run(&ctx, Command::Copy);
    paste(&mut app, &format!("{PRODUCT} selection"), true);
    assert_eq!(elements(&app).len(), 5);
    assert_eq!(chars(&elements(&app)[4]), fox);
    paste(&mut app, "newer", true);
    assert_eq!(chars(&elements(&app)[5]), "newer");

    // A picture: "Bitmap 1", then "Bitmap 2", each an instance in the middle.
    let s = app.session.as_mut().unwrap();
    let n = s.history.done().len();
    let pic = session::OutsideClip::Picture(40, 30, [0, 128, 255, 255].repeat(1200));
    for k in 1..=2 {
        s.paste_outside(&pic, (275.0, 200.0), 1_797_131_703)
            .unwrap();
        assert_eq!(s.history.done().len(), n + k);
        let media = s.doc.dom.media.as_ref().unwrap();
        let item = media.iter().last().unwrap();
        assert_eq!(item.name.as_deref(), Some(&*format!("Bitmap {k}")));
        assert_eq!(item.compression_type, None);
        assert_eq!(item.source_external_filepath, None);
        assert_eq!(item.original_compression_type.as_deref(), Some("lossless"));
        assert_eq!(
            (item.frame_right, item.frame_bottom),
            (Some(800.0), Some(600.0))
        );
        let m = ide_command::element_matrix(
            ide_command::element(&s.doc, &s.path(s.selection[0])).unwrap(),
        )
        .unwrap();
        assert_eq!((m[4], m[5]), (255.0, 185.0));
    }
    assert!(
        s.paste_outside(
            &session::OutsideClip::Picture(3000, 1, vec![0; 12000]),
            (0.0, 0.0),
            0
        )
        .is_err()
    );
    assert_eq!(s.history.done().len(), n + 2);
    app.outside_clip = true;
    assert!(!app.menu_enabled("Edit", "Paste in Place"));
    assert!(app.menu_enabled("Edit", "Paste in Center"));
}

/// `fl.addEventListener`: listeners are told of what is done in the app after their script has
/// ended, as in legacy 5.5; what they do is done, and another script removes them.
#[test]
fn jsfl_listeners_hear_the_app() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let wait = |app: &mut App| {
        for _ in 0..2000 {
            app.job_frame(&ctx);
            if app.job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the script hasn't ended");
    };
    let file = std::env::temp_dir().join(format!("sc-events-{}.txt", std::process::id()));
    let uri = ide_jsfl::publishing::path_to_uri(&file.to_string_lossy());
    std::fs::write(&file, "").unwrap();
    app.run_script(
            "on",
            &format!(
                "['documentNew', 'documentOpened', 'documentClosed', 'mouseMove',\n\
                 'documentChanged', 'layerChanged', 'frameChanged'].forEach(function (e) {{\n\
                   fl.addEventListener(e, function () {{\n\
                     var d = fl.getDocumentDOM(), t = d && d.getTimeline();\n\
                     FLfile.write('{uri}', e + (t ? ' ' + t.currentLayer + ' ' + t.currentFrame : '') +\n\
                       (e == 'mouseMove' ? ' ' + fl.tools.penLoc.x : '') + '; ', 'append');\n\
                   }}); }});\n\
                 fl.addEventListener('frameChanged', function () {{\n\
                   var t = fl.getDocumentDOM().getTimeline();\n\
                   if (t.currentFrame == 4) {{ t.setLayerProperty('name', 'Told'); fl.trace('told'); }} }});"
            ),
        );
    wait(&mut app);
    assert_eq!(app.listening.len(), 1);
    let heard = |app: &mut App| {
        app.tell_events(&ctx);
        wait(app);
        // Nothing more to say.
        app.tell_events(&ctx);
        wait(app);
        let t = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, "").unwrap();
        t.trim_end_matches("; ").to_owned()
    };
    assert_eq!(heard(&mut app), "");
    app.run(&ctx, Command::New);
    assert_eq!(
        heard(&mut app),
        "documentChanged 0 0; layerChanged 0 0; frameChanged 0 0; documentNew 0 0"
    );
    let s = app.session.as_mut().unwrap();
    s.run_jsfl("fl.getDocumentDOM().getTimeline().insertFrames(19);")
        .unwrap();
    s.set_frame(2);
    assert_eq!(heard(&mut app), "frameChanged 0 2");
    app.stage.pointer = Some(((40.0, 30.0), None));
    assert_eq!(heard(&mut app), "mouseMove 0 2 40");
    // A listener's own change: a History step, the playhead where it was.
    let n = app.session.as_ref().unwrap().history.done().len();
    app.session.as_mut().unwrap().set_frame(4);
    assert_eq!(heard(&mut app), "frameChanged 0 4");
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.history.done().len(), n + 1);
    assert_eq!(s.current().frame, 4);
    let layer = |s: &Session| {
        let l = s.timeline().unwrap().layers.as_ref().unwrap();
        l.iter().next().unwrap().name.clone()
    };
    assert_eq!(layer(s).as_deref(), Some("Told"));
    // Another document and back, then closed.
    app.run(&ctx, Command::New);
    heard(&mut app);
    app.switch_document(0);
    assert_eq!(
        heard(&mut app),
        "documentChanged 0 4; layerChanged 0 4; frameChanged 0 4"
    );
    // A script that does nothing to the other document leaves it as it is.
    app.run_script("b", "fl.trace(fl.documents.length);");
    wait(&mut app);
    assert_eq!(app.session.as_ref().unwrap().current().frame, 4);
    app.switch_document(1);
    app.run_script("c", "fl.getDocumentDOM().getTimeline().addNewLayer('x');");
    wait(&mut app);
    assert_eq!(app.others[0].current().frame, 4);
    // The other script's change is told, once its work is in the document.
    assert!(heard(&mut app).ends_with("layerChanged 0 0; frameChanged 0 0"));
    app.run_script(
            "off",
            "for (var i = 0; i < 500; i++) ['documentNew', 'documentOpened', 'documentClosed',\n\
             'mouseMove', 'documentChanged', 'layerChanged', 'frameChanged'].forEach(function (e) {\n\
               fl.removeEventListener(e, i); });",
        );
    wait(&mut app);
    app.tell_events(&ctx);
    assert!(app.listening.is_empty());
    let _ = std::fs::remove_file(&file);
}

/// History as legacy 5.5 (history1.txt … history4.txt): one step replayed keeps its name, several
/// are one "Replay Steps", steps copied and pasted one "Paste"; the selection stays, and Paste in
/// Place does nothing with steps.
#[test]
fn history_replay_and_paste() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.library.addNewItem('movie clip', 'Clip'); d.library.editItem('Clip');\n\
             d.addNewRectangle({left: 0, top: 0, right: 80, bottom: 50}, 0); d.exitEditMode();\n\
             d.library.addItemToDocument({x: 140, y: 100}, 'Clip');",
    )
    .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    let steps = |app: &App| app.session.as_ref().unwrap().history.done().len();
    let n = steps(&app);
    // Arrow keys in a row are one step; from Properties one of their own.
    app.run(&ctx, Command::Nudge(1.0, 1.0));
    app.run(&ctx, Command::Nudge(1.0, 0.0));
    assert_eq!(steps(&app), n + 1);
    app.run(&ctx, Command::MoveBy(0.0, 1.0));
    assert_eq!(steps(&app), n + 2);
    let x = |app: &App| {
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.selection.len(), 1, "still selected");
        match ide_command::element(&s.doc, &s.path(s.selection[0])) {
            Some(ide_model::PageElement::SymbolInstance(i)) => {
                let m = i.matrix.as_ref().and_then(|m| m.value.iter().next());
                m.map_or((0.0, 0.0), |m| (m.tx.unwrap_or(0.0), m.ty.unwrap_or(0.0)))
            }
            _ => panic!("the instance"),
        }
    };
    let wait = |app: &mut App| {
        for _ in 0..2000 {
            app.job_frame(&ctx);
            if app.job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the script hasn't ended");
    };
    let last = |app: &App| {
        let d = app.session.as_ref().unwrap().history.done();
        (d.len(), d.last().unwrap().label.clone())
    };
    let (n, name) = last(&app);
    let at = x(&app);
    // One.
    app.history_sel.click(n - 2, false, false);
    app.run(&ctx, Command::ReplaySteps);
    wait(&mut app);
    assert_eq!(x(&app), (at.0 + 2.0, at.1 + 1.0));
    assert_eq!(last(&app).0, n + 1);
    assert_eq!(last(&app).1, "Move");
    // Two: one step, undone at once.
    app.history_sel.click(n - 1, false, true);
    app.run(&ctx, Command::ReplaySteps);
    wait(&mut app);
    assert_eq!(x(&app), (at.0 + 4.0, at.1 + 3.0));
    assert_eq!(last(&app), (n + 2, "Replay Steps".into()));
    // Edit ▸ Repeat Replay Steps: the same steps again, as often as wanted.
    for k in 1..3 {
        assert_eq!(app.repeat_label().as_deref(), Some("Replay Steps"));
        app.run(&ctx, Command::Redo);
        wait(&mut app);
        let k = f64::from(k);
        assert_eq!(x(&app), (at.0 + 4.0 + 2.0 * k, at.1 + 3.0 + 2.0 * k));
        assert_eq!(last(&app).1, "Replay Steps");
    }
    app.run(&ctx, Command::Undo);
    app.run(&ctx, Command::Undo);
    assert_eq!(last(&app).0, n + 2);
    app.run(&ctx, Command::Undo);
    assert_eq!(last(&app).0, n + 1);
    // Copied and pasted.
    app.run(&ctx, Command::CopySteps);
    let text = app.copied_steps.clone().unwrap();
    let s = app.session.as_mut().unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    let paste = |app: &mut App, center: bool| {
        let input = egui::RawInput {
            events: vec![egui::Event::Paste(text.clone())],
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.run(ui.ctx(), Command::Paste(center)));
        out.textures_delta.clear();
    };
    paste(&mut app, false);
    assert!(app.job.is_none());
    paste(&mut app, true);
    wait(&mut app);
    assert_eq!(last(&app), (n + 2, "Paste".into()));
    assert_eq!(x(&app), (at.0 + 4.0, at.1 + 3.0));
    assert!(!name.is_empty());
}

/// Values typed in Properties' text fields stop at legacy 5.5's limits, and a Target can be any
/// name, once there is a link.
#[test]
fn text_ranges_as_legacy() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.text_new((150.0, 150.0), None).unwrap();
    s.text_type("abc def");
    s.text_end();
    s.tool = session::Tool::Selection;
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    let frame = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 1800.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.0))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let attrs = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let Some(ide_model::PageElement::Text(t)) =
            ide_command::element(&s.doc, &s.path(s.selection[0]))
        else {
            panic!("no text");
        };
        ide_command::text::chars(t)[0].1.clone()
    };
    // Types `text` in the field right of (`dx`) the label, clicked.
    let enter = |app: &mut App, label: &str, dx: f32, text: &str| {
        frame(app, vec![]);
        let at = (frame(app, vec![]).iter())
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label}"))
            .1
            + egui::vec2(dx, 0.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, vec![egui::Event::PointerMoved(at)]);
        frame(app, vec![button(true)]);
        frame(app, vec![button(false)]);
        frame(app, vec![]);
        frame(app, vec![egui::Event::Text(text.into())]);
        frame(
            app,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        frame(app, vec![]);
    };
    enter(&mut app, "Size", 74.0, "5000");
    assert_eq!(attrs(&app).size, Some(2500.0));
    enter(&mut app, "Size", 74.0, "0");
    assert_eq!(attrs(&app).size, Some(0.0));
    enter(&mut app, "Size", 74.0, "12");
    // Not without a link.
    enter(&mut app, "Target", 80.0, "myframe");
    assert_eq!(attrs(&app).target, None);
    enter(&mut app, "Link", 80.0, "http://a.b");
    assert_eq!(attrs(&app).url.as_deref(), Some("http://a.b"));
    enter(&mut app, "Target", 80.0, "myframe");
    assert_eq!(attrs(&app).target.as_deref(), Some("myframe"));
}

/// An input method composing in stage text: its text in the field until finished or given
/// up, the system asked for it only while a field is edited, and one History step.
#[test]
fn input_method_in_stage_text() {
    use egui::ImeEvent as I;
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let frame = |app: &mut App, events: Vec<I>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events: events.into_iter().map(egui::Event::Ime).collect(),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        out.platform_output.ime
    };
    let show = |t: &str, active: Option<std::ops::Range<usize>>| I::Preedit {
        text: t.into(),
        active_range_chars: active,
    };
    for _ in 0..3 {
        assert!(frame(&mut app, vec![]).is_none());
    }
    let s = app.session.as_mut().unwrap();
    s.text_new((150.0, 150.0), None).unwrap();
    s.text_type("ab");
    s.text_caret(1, false);
    let n = s.history.done().len();
    // The text, the caret and whether something is being composed.
    let state = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let t: String = ide_command::text::chars(s.edited_text().unwrap())
            .iter()
            .map(|c| c.0)
            .collect();
        let e = s.text_edit.as_ref().unwrap();
        (t, e.caret, e.composing.is_some())
    };
    let is = |t: &str, caret: usize, composing: bool| (t.to_owned(), caret, composing);
    assert!(frame(&mut app, vec![]).is_some(), "asked for");
    // Told of nothing: nothing happens, a selection stays.
    app.session.as_mut().unwrap().text_caret(2, true);
    frame(&mut app, vec![show("", None), I::Commit(String::new())]);
    assert_eq!(state(&app), is("ab", 2, false));
    app.session.as_mut().unwrap().text_caret(1, false);
    // Composed, converted, finished.
    frame(&mut app, vec![show("に", None)]);
    assert_eq!(state(&app), is("aにb", 2, true));
    frame(&mut app, vec![show("にほん", Some(0..2))]);
    assert_eq!(state(&app), is("aにほんb", 3, true));
    frame(&mut app, vec![show("", None), I::Commit("日本".into())]);
    assert_eq!(state(&app), is("a日本b", 3, false));
    // Given up.
    frame(&mut app, vec![show("k", None)]);
    frame(&mut app, vec![show("", None)]);
    assert_eq!(state(&app), is("a日本b", 3, false));
    // Finished without having been shown, and a correction around the caret.
    frame(&mut app, vec![I::Commit("語".into())]);
    assert_eq!(state(&app), is("a日本語b", 4, false));
    frame(
        &mut app,
        vec![I::DeleteSurrounding {
            before_chars: 1,
            after_chars: 1,
        }],
    );
    assert_eq!(state(&app), is("a日本", 3, false));
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.history.done().len(), n, "one run of typing");
    // The caret moved meanwhile: what was composed stays.
    frame(&mut app, vec![show("go", Some(0..1))]);
    let s = app.session.as_mut().unwrap();
    s.text_caret(0, false);
    assert_eq!(state(&app), is("a日本go", 0, false));
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.history.done().len(), n + 1);
    s.text_end();
    assert!(frame(&mut app, vec![]).is_none());
}

/// Edit ▸ Repeat: the last command's step again, offered on the Redo item while there's nothing to
/// redo and that step is still the last.
#[test]
fn edit_repeat_runs_the_last_command_again() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let layers = |app: &App| {
        let s = app.session.as_ref().unwrap();
        s.doc
            .timeline(&ide_model::TimelineRef::Scene(0))
            .unwrap()
            .layers
            .iter()
            .flat_map(|l| l.iter())
            .count()
    };
    assert_eq!(app.repeat_label(), None);
    let new_layer = Command::Layer(session::LayerAction::New(ide_command::layers::Kind::Normal));
    app.run(&ctx, new_layer);
    assert_eq!(layers(&app), 2);
    let label = app.repeat_label().expect("repeatable");
    app.run(&ctx, Command::Redo);
    assert_eq!(layers(&app), 3);
    assert_eq!(app.repeat_label(), Some(label));
    // Undone: Redo redoes, no Repeat.
    app.run(&ctx, Command::Undo);
    assert_eq!(app.repeat_label(), None);
    app.run(&ctx, Command::Redo);
    assert_eq!(layers(&app), 3);
    // Selections and views make no step: Repeat stays.
    app.run(&ctx, Command::ZoomIn);
    assert!(app.repeat_label().is_some());
}

/// Closing, quitting or opening over a changed document asks first, as legacy 5.5 does: Cancel
/// keeps it, Don't Save gives it up, File ▸ Revert (only with a saved, changed document; reloads
/// the file), Save All and Close All with one document, and New from Template (untitled,
/// `templateFilename` naming the template, its `.xfl` marker renamed).
#[test]
fn revert_save_all_close_all_and_templates() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let dir = std::env::temp_dir().join(format!("splashcraft-revert-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    app.run(&ctx, Command::New);
    // Untitled: nothing to revert to.
    app.session.as_mut().unwrap().dirty = true;
    app.run(&ctx, Command::Revert);
    assert!(!app.revert_prompt);
    // Saved: Save All saves it (marker named after the file).
    let path = dir.join("r.fla");
    app.session.as_mut().unwrap().file = Some(path.clone());
    app.run(&ctx, Command::SaveAll);
    assert!(!app.session.as_ref().unwrap().dirty);
    let x = ide_xfl::XflFiles::from_zip(&std::fs::read(&path).unwrap()).unwrap();
    assert!(x.get("r.xfl").is_some() && x.get("Untitled-1.xfl").is_none());
    // Unchanged: nothing to revert.
    app.run(&ctx, Command::Revert);
    assert!(!app.revert_prompt);
    let s = app.session.as_mut().unwrap();
    s.edit(
        "Document Settings",
        ide_command::Command::SetDocument(ide_command::DocumentSettings {
            width: 600.0,
            ..ide_command::DocumentSettings::of(&s.doc.dom)
        }),
    )
    .unwrap();
    assert!(s.dirty && s.doc.dom.view_angle_3d.is_some());
    app.run(&ctx, Command::Revert);
    assert!(app.revert_prompt);
    app.revert_prompt = false;
    app.revert();
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.doc.dom.width(), 550.0);
    assert!(!s.dirty && s.file.as_deref() == Some(path.as_path()));
    // A template: the saved file made into one, then a new document from it.
    let tpl = dir.join("Ads").join("Banner.fla");
    std::fs::create_dir_all(tpl.parent().unwrap()).unwrap();
    std::fs::write(
        &tpl,
        save_template::template_bytes(&s.doc, "A banner.", "Banner"),
    )
    .unwrap();
    app.new_from_template(&tpl);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.name, "Untitled-2.fla");
    assert!(s.file.is_none());
    assert_eq!(s.doc.dom.template_description.as_deref(), Some("A banner."));
    assert_eq!(
        s.doc.dom.template_filename.as_deref(),
        Some(tpl.to_string_lossy().as_ref())
    );
    assert!(s.doc.other.get("Untitled-2.xfl").is_some());
    // Close All closes it.
    app.run(&ctx, Command::CloseAll);
    assert!(app.session.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Saving: Save All asks for each untitled document until one is cancelled, a file another document
/// has open is refused, and a read-only one asks for another.
#[test]
fn saving_as_legacy() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let dir = std::env::temp_dir().join(format!("splashcraft-saving-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let asking = |app: &App| app.open.as_ref().and_then(|o| o.save.clone());
    let name = |app: &App| app.session.as_ref().unwrap().name.clone();
    let choose = |app: &mut App, f: &str| {
        app.open = None;
        app.save_chosen(&ctx, &dir.join(f));
    };
    for _ in 0..3 {
        app.run(&ctx, Command::New);
    }
    app.switch_document(0);
    assert!(app.save_to(&dir.join("a.fla"), true));
    app.switch_document(2);
    // Each untitled one in turn, then back.
    app.run(&ctx, Command::SaveAll);
    assert_eq!(asking(&app).unwrap(), "Untitled-2.fla");
    choose(&mut app, "b.fla");
    assert_eq!(asking(&app).unwrap(), "Untitled-3.fla");
    // Cancelled: no more.
    app.open = None;
    app.save_cancelled();
    assert!(app.open.is_none() && app.saving_all.is_none());
    assert_eq!(name(&app), "Untitled-3.fla");
    // Over a file open in another tab: two alerts, nothing written.
    let before = std::fs::read(dir.join("a.fla")).unwrap();
    app.run(&ctx, Command::SaveAll);
    choose(&mut app, "a.fla");
    assert_eq!(
        app.class_alert.take().unwrap().0,
        "a.fla is already open in another window."
    );
    assert_eq!(
        app.next_alerts.pop_front().unwrap(),
        format!(
            "Unable to save the document as \"{}\".\n\nPlease try saving to a different \
                 filename or to a different location.",
            dir.join("a.fla").display()
        )
    );
    assert!(app.open.is_none() && app.saving_all.is_none());
    assert!(app.session.as_ref().unwrap().file.is_none());
    assert_eq!(std::fs::read(dir.join("a.fla")).unwrap(), before);
    // Read-only: Save asks for another file; the same one again is refused, and it asks
    // again.
    app.switch_document(0);
    let mut m = std::fs::metadata(dir.join("a.fla")).unwrap().permissions();
    m.set_readonly(true);
    std::fs::set_permissions(dir.join("a.fla"), m).unwrap();
    app.run(&ctx, Command::Save);
    assert_eq!(asking(&app).unwrap(), "a.fla");
    assert!(app.class_alert.is_none());
    choose(&mut app, "a.fla");
    assert_eq!(
        app.class_alert.take().unwrap().0,
        format!(
            "The file '{}' is read-only.  Please try again with a different filename.",
            dir.join("a.fla").display()
        )
    );
    assert!(app.open.is_some());
    choose(&mut app, "c.fla");
    assert!(app.open.is_none() && name(&app) == "c.fla");
    // An uncompressed document is opened once, and its folder is asked about before
    // another document replaces it.
    assert!(app.save_to(&dir.join("x.xfl"), true));
    let n = app.doc_count();
    app.open_path(&dir.join("x"));
    assert_eq!((app.doc_count(), name(&app)), (n, "x.xfl".into()));
    app.switch_document(1);
    assert!(!app.save_to(&dir.join("x.xfl"), true));
    assert!(
        app.class_alert
            .take()
            .unwrap()
            .0
            .starts_with("x.xfl is already open")
    );
    // A folder renamed outside: saved where it is.
    app.switch_document(0);
    app.run(&ctx, Command::CloseAll);
    while app.save_prompt.is_some() {
        app.answer_save_prompt(&ctx, save_prompt::Choice::DontSave);
    }
    assert_eq!(app.doc_count(), 0);
    std::fs::rename(dir.join("x"), dir.join("y")).unwrap();
    app.open_path(&dir.join("y"));
    app.run(&ctx, Command::Save);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.file.as_deref(), Some(dir.join("y/y.xfl").as_path()));
    assert!(!dir.join("y/x").exists() && !dir.join("y/x.xfl").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Several documents: New and Open add tabs after the others, an open file is switched
/// to rather than opened twice, Ctrl+Tab cycles, a closed tab's right-hand neighbour
/// becomes active, Save All saves those with files, Close All prompts for each changed
/// one (Cancel stops), and Quit closes them all.
#[test]
fn document_tabs() {
    use save_prompt::Choice;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let names = |app: &App| -> Vec<String> {
        (0..app.doc_count())
            .map(|i| app.doc_at(i).unwrap().name.clone())
            .collect()
    };
    for _ in 0..3 {
        app.run(&ctx, Command::New);
    }
    assert_eq!(
        names(&app),
        ["Untitled-1.fla", "Untitled-2.fla", "Untitled-3.fla"]
    );
    assert_eq!(app.active_at, 2);
    app.run(&ctx, Command::NextDocument(false));
    assert_eq!(app.active_at, 0);
    assert_eq!(app.session.as_ref().unwrap().name, "Untitled-1.fla");
    app.run(&ctx, Command::NextDocument(true));
    assert_eq!(app.session.as_ref().unwrap().name, "Untitled-3.fla");
    // Edits stay with their document.
    app.run(&ctx, Command::SwitchDocument(1));
    app.session.as_mut().unwrap().dirty = true;
    app.run(&ctx, Command::SwitchDocument(0));
    assert!(!app.session.as_ref().unwrap().dirty);
    assert!(app.doc_at(1).unwrap().dirty);
    assert_eq!(doc_label(app.doc_at(1).unwrap()), "Untitled-2*");

    // Save All: the one with a file saved, Save As for the first untitled.
    let dir = std::env::temp_dir().join(format!("splashcraft-tabs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("a.fla");
    app.session.as_mut().unwrap().file = Some(a.clone());
    app.run(&ctx, Command::SaveAll);
    assert!(a.exists());
    assert!(app.open.as_ref().is_some_and(|d| d.save.is_some()));
    app.open = None;
    // Opening a.fla again: its tab, not a fourth.
    app.run(&ctx, Command::OpenRecent(a.clone()));
    assert_eq!(app.doc_count(), 3);
    assert_eq!(
        app.session.as_ref().unwrap().file.as_deref(),
        Some(a.as_path())
    );
    assert_eq!(app.active_at, 0);

    // Closing tab 0: tab 1 (now 0) is active.
    app.run(&ctx, Command::CloseDocument(0));
    assert_eq!(names(&app), ["Untitled-2.fla", "Untitled-3.fla"]);
    assert_eq!(app.active_at, 0);
    // Close All: Untitled-2 is changed: the prompt; Cancel keeps both.
    app.run(&ctx, Command::CloseAll);
    assert!(matches!(app.save_prompt, Some(Discard::Close)));
    app.answer_save_prompt(&ctx, Choice::Cancel);
    assert_eq!(app.doc_count(), 2);
    assert!(app.closing_all.is_none());
    // Quit: the prompt for the changed one, Don't Save, then the rest close and it quits.
    app.request_quit(&ctx);
    assert!(app.save_prompt.is_some() && !app.quit_ok);
    app.answer_save_prompt(&ctx, Choice::DontSave);
    assert_eq!(app.doc_count(), 0);
    assert!(app.quit_ok);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Scripts see every open document (`fl.documents`, in tab order, the active one
/// current): an edit to another tab's document goes to that tab (one undoable step),
/// one the script closes closes, and one it makes becomes a tab.
#[test]
fn scripts_see_every_document() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    for _ in 0..3 {
        app.run(&ctx, Command::New);
    }
    app.run(&ctx, Command::SwitchDocument(1));
    let script = r#"
            var names = [];
            for (var i = 0; i < fl.documents.length; i++) names.push(fl.documents[i].name);
            fl.trace(names.join(","));
            fl.trace(fl.getDocumentDOM().name);
            fl.documents[0].addNewRectangle({left: 0, top: 0, right: 20, bottom: 20}, 0);
            fl.documents[2].close(false);
            fl.createDocument();
        "#;
    app.run_script_now("t", script);
    let out = app.output.text.clone();
    assert!(
        out.contains("Untitled-1.fla,Untitled-2.fla,Untitled-3.fla\nUntitled-2.fla"),
        "{out}"
    );
    let names: Vec<String> = (0..app.doc_count())
        .map(|i| app.doc_at(i).unwrap().name.clone())
        .collect();
    assert_eq!(
        names,
        ["Untitled-1.fla", "Untitled-2.fla", "Untitled-4.fla"]
    );
    assert_eq!(app.session.as_ref().unwrap().name, "Untitled-4.fla");
    let first = app.doc_at(0).unwrap();
    let tl = first.doc.scenes().next().unwrap();
    let layer = tl.layers.as_ref().unwrap().iter().next().unwrap();
    let frame = layer.frames.as_ref().unwrap().iter().next().unwrap();
    let elements = frame.elements.as_ref().map_or(0, |e| e.iter().count());
    assert_eq!(elements, 1);
    assert!(first.dirty && first.history.can_undo());
    let second = app.doc_at(1).unwrap();
    assert!(!second.dirty);
}

/// Save Default: new documents from File ▸ New, the New Document dialog and a script's
/// `fl.createDocument()` start with the saved grid, guides and snapping settings; open documents
/// keep theirs.
#[test]
fn new_documents_take_saved_defaults() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let mut v = ide_command::ViewSettings::of(&app.session.as_ref().unwrap().doc);
    v.grid_snap = true;
    v.grid_spacing.0 = 13.0;
    app.prefs.view_defaults.save_grid(&v);
    v.guides_locked = true;
    app.prefs.view_defaults.save_guides(&v);
    v.pixel_snap = true;
    app.prefs.view_defaults.save_snapping(&v);
    let check = |d: &ide_model::Document| {
        let x = &d.dom;
        assert_eq!(x.grid_spacing(), (13.0, 10.0));
        assert_eq!(x.grid_snap_to, Some(true));
        assert_eq!(x.guides_locked, Some(true));
        assert_eq!(x.pixel_snap, Some(true));
    };
    assert_eq!(app.doc_at(0).unwrap().doc.dom.grid_snap_to, None);
    app.run(&ctx, Command::New);
    check(&app.session.as_ref().unwrap().doc);
    let t = new_document::TYPES
        .iter()
        .find(|t| t.name == "ActionScript 2.0")
        .unwrap();
    app.new_outcome(
        &ctx,
        new_document::Outcome::Create(new_document::settings_for(t)),
    );
    check(&app.session.as_ref().unwrap().doc);
    app.run_script_now("t", "fl.createDocument();");
    assert_eq!(app.doc_count(), 4);
    check(&app.session.as_ref().unwrap().doc);
}

/// Auto-Recovery: after the interval a saved, changed document without Auto-Save is asked about
/// first; then its copy `RECOVER_<name>` is written beside it, kept by Save, deleted when the
/// document closes.
#[test]
fn auto_recovery_writes_copies() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let dir = std::env::temp_dir().join(format!("splashcraft-recovery-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.fla");
    app.save_to(&path, true);
    let copy = dir.join("RECOVER_a.fla");
    let s = app.session.as_mut().unwrap();
    s.edit(
        "Document Settings",
        ide_command::Command::SetDocument(ide_command::DocumentSettings {
            frame_rate: 12.0,
            ..ide_command::DocumentSettings::of(&s.doc.dom)
        }),
    )
    .unwrap();
    let minutes = f64::from(prefs::behavior().auto_recovery_minutes);
    app.auto_recovery(100.0);
    app.auto_recovery(100.0 + minutes * 60.0 - 1.0);
    assert!(app.recovery_ask.is_none() && !copy.exists());
    app.auto_recovery(100.0 + minutes * 60.0);
    let id = app.session.as_ref().unwrap().id;
    assert_eq!(
        app.recovery_ask.as_ref().map(|a| (a.0, a.1.clone())),
        Some((id, path.display().to_string()))
    );
    // Answered No: the copy is written, the document left as it is.
    app.recovery_ask = None;
    app.write_recovery_copies();
    let s = app.session.as_ref().unwrap();
    assert!(s.dirty && s.recovery_asked);
    assert_eq!(std::fs::read(&copy).unwrap(), s.fla_bytes_as("RECOVER_a"));
    // Saved: the copy stays; closed: it goes.
    app.save_to(&path, false);
    app.auto_recovery(2000.0);
    assert!(copy.exists());
    app.discard(&ctx, Discard::Close);
    app.auto_recovery(2001.0);
    assert!(!copy.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// How long repaints and edits take (gap analysis §6), for the documents named in
/// `SPLASHCRAFT_TIMES` (separated by `:`):
/// `SPLASHCRAFT_TIMES=a.fla cargo test --release -p splashcraft --lib repaint_times -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn repaint_times() {
    let list = std::env::var("SPLASHCRAFT_TIMES").expect("SPLASHCRAFT_TIMES");
    for path in list.split(':') {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = App::headless();
        app.open_path(std::path::Path::new(path));
        let pass = |app: &mut App| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1600.0, 1000.0),
                )),
                ..Default::default()
            };
            let t = std::time::Instant::now();
            let _ = ctx.run_ui(input, |ui| app.draw(ui));
            t.elapsed().as_secs_f64() * 1000.0
        };
        let median = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        println!("{path}");
        for tab in 0..6 {
            app.request_panel(tab);
            let first = pass(&mut app);
            pass(&mut app);
            let m = median((0..15).map(|_| pass(&mut app)).collect());
            println!("  panel {tab}: first {first:.2} ms, then {m:.2} ms");
        }
        // The Library with every folder open, then with everything selected.
        app.request_panel(1);
        let s = app.session.as_ref().unwrap();
        let names: Vec<String> = (s.doc.symbols.values())
            .filter_map(|f| f.item.name.clone())
            .collect();
        app.library.unfold_all(&ctx, s);
        pass(&mut app);
        let m = median((0..5).map(|_| pass(&mut app)).collect());
        println!("  Library, folders open: {m:.2} ms");
        (app.session.as_mut().unwrap()).select_library(names.clone(), None);
        let first = pass(&mut app);
        let m = median((0..5).map(|_| pass(&mut app)).collect());
        println!(
            "  Library, {} selected: first {first:.2} ms, then {m:.2} ms",
            names.len()
        );
        (app.session.as_mut().unwrap()).select_library(Vec::new(), None);
        let mut edit = Vec::new();
        let mut draw = Vec::new();
        // In this symbol rather than the first scene.
        if let Ok(name) = std::env::var("SPLASHCRAFT_SYMBOL") {
            app.session.as_mut().unwrap().edit_symbol(&name);
        }
        let n = std::env::var("SPLASHCRAFT_EDITS").map_or(9, |n| n.parse().unwrap());
        for k in 0..n {
            let s = app.session.as_mut().unwrap();
            s.select_all();
            let t = std::time::Instant::now();
            s.nudge(if k % 2 == 0 { 1.0 } else { -1.0 }, 0.0);
            edit.push(t.elapsed().as_secs_f64() * 1000.0);
            draw.push(pass(&mut app));
        }
        println!(
            "  edit {:.2} ms, its repaint {:.2} ms",
            median(edit),
            median(draw)
        );
    }
}

/// An error in the program: each changed document's copy is written before it ends, with
/// Auto-Recovery off too.
#[test]
fn a_panic_keeps_what_is_unsaved() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.prefs.behavior.auto_recovery = false;
    let dir = std::env::temp_dir().join(format!("splashcraft-panic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for n in ["a.fla", "b.fla", "c.fla"] {
        app.run(&ctx, Command::New);
        app.save_to(&dir.join(n), true);
        if n != "c.fla" {
            let s = app.session.as_mut().unwrap();
            let set = ide_command::DocumentSettings {
                frame_rate: 12.0,
                ..ide_command::DocumentSettings::of(&s.doc.dom)
            };
            s.edit("Document Settings", ide_command::Command::SetDocument(set))
                .unwrap();
        }
    }
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        app.guarded(|_| panic!("on purpose"));
    }));
    assert_eq!(*r.unwrap_err().downcast::<&str>().unwrap(), "on purpose");
    for n in ["a", "b"] {
        let doc = session::load_path(&dir.join(format!("RECOVER_{n}.fla"))).unwrap();
        assert_eq!(doc.dom.frame_rate(), 12.0);
    }
    assert!(!dir.join("RECOVER_c.fla").exists());
    let t = recovery::crash_text(&[dir.join("RECOVER_a.fla")], &["x.fla".into()]);
    assert!(t.contains("RECOVER_a.fla") && t.contains("couldn't be saved:\nx.fla"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Auto-Save: a saved document with changes is saved once its interval has passed since
/// the first change; an untitled one asks for a file (Save As) once.
#[test]
fn auto_save_saves_after_its_interval() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let dir = std::env::temp_dir().join(format!("splashcraft-autosave-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.fla");
    app.save_to(&path, true);
    let saved = std::fs::read(&path).unwrap();
    let s = app.session.as_mut().unwrap();
    s.edit(
        "Document Settings",
        ide_command::Command::SetDocument(ide_command::DocumentSettings {
            auto_save: true,
            auto_save_minutes: 1,
            ruler_units: 0,
            ..ide_command::DocumentSettings::of(&s.doc.dom)
        }),
    )
    .unwrap();
    assert!(s.dirty);
    app.auto_save(&ctx, 100.0);
    app.auto_save(&ctx, 159.0);
    assert!(app.session.as_ref().unwrap().dirty);
    app.auto_save(&ctx, 160.0);
    assert!(!app.session.as_ref().unwrap().dirty);
    assert_ne!(std::fs::read(&path).unwrap(), saved);
    assert!(app.status.starts_with("Auto-saved"));

    // Untitled: Save As once.
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.edit(
        "Document Settings",
        ide_command::Command::SetDocument(ide_command::DocumentSettings {
            auto_save: true,
            auto_save_minutes: 1,
            ..ide_command::DocumentSettings::of(&s.doc.dom)
        }),
    )
    .unwrap();
    app.auto_save(&ctx, 200.0);
    app.auto_save(&ctx, 260.0);
    assert!(app.open.as_ref().is_some_and(|d| d.save.is_some()));
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.doc.dom.auto_save_has_prompted, Some(true));
    app.open = None;
    app.auto_save(&ctx, 400.0);
    app.auto_save(&ctx, 1000.0);
    assert!(app.open.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Saving writes legacy 5.5's XMP packet: made on the first save, kept by the next; and a new
/// document's SWF then carries it.
#[test]
fn saving_writes_the_xmp_packet() {
    use ide_model::xmp;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let dir = std::env::temp_dir().join(format!("splashcraft-xmp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let read = |p: &std::path::Path| {
        let x = ide_xfl::XflFiles::from_zip(&std::fs::read(p).unwrap()).unwrap();
        String::from_utf8(x.get(xmp::PATH).expect("XMP").to_vec()).unwrap()
    };
    let a = dir.join("a.fla");
    app.save_to(&a, true);
    let first = read(&a);
    assert_eq!(xmp::field(&first, "xmp:CreatorTool"), Some(xmp::TOOL));
    assert!(xmp::instance_id(&first).is_some_and(|i| i.len() == 32));
    app.save_to(&a, false);
    assert_eq!(read(&a), first);
    assert!(!app.session.as_ref().unwrap().dirty);
    app.run(&ctx, Command::Publish);
    let swf = std::fs::read(dir.join("a.swf")).expect("published");
    let body = swf::decompress_swf(&swf[..]).unwrap().data;
    assert!(String::from_utf8_lossy(&body).contains("<dc:format>application/x-shockwave-flash"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// File Info… on a new document makes its packet with the fields; the first save only
/// dates it (same ID), and the SWF carries the fields.
#[test]
fn file_info_before_first_save() {
    use ide_model::{file_info, xmp};
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.run(&ctx, Command::FileInfo);
    assert!(app.file_info.is_some());
    app.file_info = None;
    let info = file_info::Info {
        title: "Hello".into(),
        keywords: "a, b".into(),
        rating: 2,
        ..Default::default()
    };
    let s = app.session.as_mut().unwrap();
    s.dirty = false;
    s.set_file_info(&info, "2026-11-28T10:00:00-08:00");
    assert!(s.dirty);
    assert!(!s.history.can_undo());
    let made = s.xmp_packet().unwrap();
    let id = xmp::instance_id(&made).unwrap().to_owned();
    assert_eq!(s.file_info().keywords, "a; b");
    let dir = std::env::temp_dir().join(format!("splashcraft-fi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("a.fla");
    app.save_to(&a, true);
    let x = ide_xfl::XflFiles::from_zip(&std::fs::read(&a).unwrap()).unwrap();
    let saved = String::from_utf8(x.get(xmp::PATH).unwrap().to_vec()).unwrap();
    assert_eq!(xmp::instance_id(&saved), Some(id.as_str()));
    assert!(!saved.contains("2026-11-28T10:00:00-08:00</xmp:ModifyDate>"));
    assert_eq!(file_info::read(&saved).title, "Hello");
    app.run(&ctx, Command::Publish);
    let swf = std::fs::read(dir.join("a.swf")).expect("published");
    let body = swf::decompress_swf(&swf[..]).unwrap().data;
    assert!(String::from_utf8_lossy(&body).contains(">Hello</rdf:li>"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Save writes it to its file first.
#[test]
fn save_prompt_guards_changes() {
    use save_prompt::Choice;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let dirty = |app: &mut App| app.session.as_mut().unwrap().dirty = true;
    // Unchanged: closes at once.
    app.run(&ctx, Command::Close);
    assert!(app.session.is_none() && app.save_prompt.is_none());

    app.run(&ctx, Command::New);
    dirty(&mut app);
    app.run(&ctx, Command::Close);
    assert!(matches!(app.save_prompt, Some(Discard::Close)));
    assert!(app.session.is_some());
    app.answer_save_prompt(&ctx, Choice::Cancel);
    assert!(app.save_prompt.is_none() && app.session.is_some());
    // New over a changed document: a tab of its own, no prompt (the changed one is
    // closed without saving here, to go on with one document).
    let before = app.session.as_ref().unwrap().name.clone();
    app.run(&ctx, Command::New);
    assert!(app.save_prompt.is_none());
    assert_ne!(app.session.as_ref().unwrap().name, before);
    assert_eq!(app.doc_count(), 2);
    app.run(&ctx, Command::SwitchDocument(0));
    assert_eq!(app.session.as_ref().unwrap().name, before);
    app.run(&ctx, Command::Close);
    app.answer_save_prompt(&ctx, Choice::DontSave);
    assert_eq!(app.doc_count(), 1);
    assert!(!app.quit_ok);

    // Save writes the document's file, then quits.
    let dir = std::env::temp_dir().join(format!("splashcraft-prompt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("p.fla");
    app.session.as_mut().unwrap().file = Some(path.clone());
    dirty(&mut app);
    app.run(&ctx, Command::Quit);
    assert!(matches!(app.save_prompt, Some(Discard::Quit)) && !app.quit_ok);
    app.answer_save_prompt(&ctx, Choice::Save);
    assert!(path.exists() && app.quit_ok);
    assert!(!app.session.as_ref().unwrap().dirty);
    // Untitled: Save goes through Save As, and quits once that saves.
    app.quit_ok = false;
    app.session.as_mut().unwrap().file = None;
    dirty(&mut app);
    app.run(&ctx, Command::Quit);
    app.answer_save_prompt(&ctx, Choice::Save);
    assert!(app.open.as_ref().is_some_and(|d| d.save.is_some()));
    assert!(matches!(app.after_save, Some(Discard::Quit)) && !app.quit_ok);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A script's `fl.quit()` is File ▸ Quit, which asks about a changed document;
/// `fl.quit(false)` gives the changes up.
#[test]
fn scripts_quit() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.session.as_mut().unwrap().dirty = true;
    app.run_script_now("quit", "fl.quit();");
    app.script_requests(&ctx);
    assert!(matches!(app.save_prompt, Some(Discard::Quit)) && !app.quit_ok);
    app.run_script_now("quit", "fl.quit(false);");
    app.script_requests(&ctx);
    assert!(app.save_prompt.is_none() && app.quit_ok);
}

/// The Swatches panel's Duplicate Swatch (the copy at the end, selected), Delete Swatch, Sort by
/// Color and Web 216 (back to legacy 5.5's palette, no lists of the document's own).
#[test]
fn swatch_menu() {
    use ide_command::swatches;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let doc = |app: &App| swatches::of(&app.session.as_ref().unwrap().doc);
    let n = doc(&app).solids.len();
    app.swatch_menu(color::SwatchMenu::Duplicate);
    assert_eq!(doc(&app).solids.len(), n, "nothing selected");
    app.session.as_mut().unwrap().selected_swatch = Some((false, 30));
    app.swatch_menu(color::SwatchMenu::Duplicate);
    assert_eq!(doc(&app).solids.len(), n + 1);
    assert_eq!(doc(&app).solids[n], doc(&app).solids[30]);
    assert_eq!(
        app.session.as_ref().unwrap().selected_swatch,
        Some((false, n))
    );
    app.swatch_menu(color::SwatchMenu::Delete);
    assert_eq!(doc(&app).solids.len(), n);
    app.session.as_mut().unwrap().selected_swatch = Some((true, 0));
    app.swatch_menu(color::SwatchMenu::Duplicate);
    assert_eq!(doc(&app).gradients.len(), 8);
    app.swatch_menu(color::SwatchMenu::Sort);
    let sorted = doc(&app).solids;
    assert_eq!(sorted.last().map(|c| c.0.as_str()), Some("#FFFFFF"));
    app.swatch_menu(color::SwatchMenu::Web216);
    assert_eq!(doc(&app), swatches::defaults());
}

/// Manage Saved Commands: renaming keeps the script, refuses bad names and another
/// command's name, allows a change of case; the dialog opens without a document.
#[test]
fn manage_saved_commands() {
    let dir = std::env::temp_dir().join(format!("splashcraft-cmds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let a = command_file(&dir, " Move Up ").unwrap();
    assert_eq!(a, dir.join("Move Up.jsfl"));
    std::fs::write(&a, "fl.trace(1);").unwrap();
    let b = command_file(&dir, "Other").unwrap();
    std::fs::write(&b, "fl.trace(2);").unwrap();
    for bad in ["", "  ", "a/b", "a\\b", "a:b", ".hidden"] {
        assert!(rename_command(&a, bad).is_err(), "{bad:?}");
    }
    assert!(rename_command(&a, "Other").unwrap_err().contains("already"));
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "fl.trace(2);");
    let moved = rename_command(&a, "Nudge").unwrap();
    assert_eq!(moved, dir.join("Nudge.jsfl"));
    assert!(!a.exists());
    assert_eq!(std::fs::read_to_string(&moved).unwrap(), "fl.trace(1);");
    let cased = rename_command(&moved, "NUDGE").unwrap();
    assert_eq!(std::fs::read_to_string(&cased).unwrap(), "fl.trace(1);");
    assert_eq!(rename_command(&cased, "NUDGE").unwrap(), cased);
    std::fs::remove_dir_all(&dir).unwrap();

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    assert_eq!(
        App::menu_command("Commands", "Manage Saved Commands…"),
        Some(Command::ManageCommands)
    );
    app.run(&ctx, Command::ManageCommands);
    assert!(app.manage_commands.is_some());
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
    out.textures_delta.clear();
    assert!(app.manage_commands.is_some());
}

/// The stage menu's motion entries: greyed for an instance without a tween, the
/// timeline's commands on its layer once it has one.
#[test]
fn stage_menu_motion_entries() {
    use stage_menu::Act;
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    let square = ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1);
    s.draw_shape("Rectangle", &square).unwrap();
    let er = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![er];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    for a in [
        Act::CopyMotion,
        Act::CopyMotionAs3,
        Act::SaveMotionPreset,
        Act::ReversePath,
    ] {
        assert!(app.stage_act(a).0.is_none(), "{a:?} without a tween");
    }
    app.run(&ctx, Command::Frames(FrameAction::MotionTween));
    let s = app.session.as_mut().unwrap();
    s.frame_sel = None;
    s.set_frame(3);
    s.selection = vec![er];
    let (copy, _) = app.stage_act(Act::CopyMotion);
    assert!(matches!(copy, Some(Command::AtFrame(0, 3, _))), "{copy:?}");
    assert!(app.stage_act(Act::SaveMotionPreset).0.is_some());
    // Asking left the timeline's own selection alone.
    assert!(app.session.as_ref().unwrap().frame_sel.is_none());
    app.run(&ctx, copy.unwrap());
    assert!(
        app.status.is_empty() || !app.status.contains("Select"),
        "{}",
        app.status
    );
}

/// Arrange ▸ Lock / Unlock All, Duplicate Symbol and Show in Library through the app.
#[test]
fn lock_duplicate_and_show_in_library() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    let square = ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1);
    s.draw_shape("Rectangle", &square).unwrap();
    let er = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![er];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    // Show in Library selects the instance's symbol.
    let s = app.session.as_mut().unwrap();
    s.selected_item = None;
    app.run(&ctx, Command::ShowInLibrary);
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.selected_item.as_deref(), Some("Box"));
    // Duplicate Symbol: the dialog offers "Box copy"; the instance shows the copy.
    app.run(&ctx, Command::DuplicateSymbol);
    assert_eq!(app.duplicate_symbol.as_deref(), Some("Box copy"));
    app.duplicate_symbol = None;
    let s = app.session.as_mut().unwrap();
    s.duplicate_symbol("Box copy", 2).unwrap();
    assert_eq!(s.selected_symbol().as_deref(), Some("Box copy"));
    // Lock: no longer selected, and Select All passes it by.
    app.run(&ctx, Command::Lock);
    let s = app.session.as_mut().unwrap();
    assert!(s.selection.is_empty());
    s.select_all();
    assert!(s.selection.is_empty());
    // Unlock All frees and selects it.
    app.run(&ctx, Command::UnlockAll);
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.selection, vec![er]);
    s.undo();
    s.select_all();
    assert!(s.selection.is_empty());
}

/// The stage's right-click menus: every entry that runs something names a main-menu
/// item that has a command, and each kind gets its menu.
#[test]
fn stage_menus_run_main_menu_commands() {
    use stage_menu::{Entry, Kind};
    fn walk(es: &[Entry], out: &mut Vec<(&'static str, &'static str)>) {
        for e in es {
            match e {
                Entry::Item(_, Some(t)) => out.push(*t),
                Entry::Sub(_, v) => walk(v, out),
                _ => {}
            }
        }
    }
    let kinds = [
        Kind::Stage,
        Kind::Shape,
        Kind::Object,
        Kind::Group,
        Kind::Symbol,
        Kind::StaticText,
        Kind::FieldText,
        Kind::Bitmap,
        Kind::Video,
        Kind::Several,
    ];
    for k in kinds {
        let mut targets = Vec::new();
        walk(&stage_menu::menu(k), &mut targets);
        assert!(!targets.is_empty(), "{k:?}");
        for (t, i) in targets {
            let listed = MENUS
                .iter()
                .any(|(title, items)| *title == t && items.contains(&i));
            assert!(listed, "{k:?}: {t} ▸ {i} isn't in the main menu");
            assert!(
                App::menu_command(t, i).is_some(),
                "{k:?}: {t} ▸ {i} has no command"
            );
        }
    }
    // The bitmap menu swaps bitmaps; the empty stage's has the view settings.
    let labels = |k| {
        let mut v = Vec::new();
        fn names(es: &[Entry], v: &mut Vec<&'static str>) {
            for e in es {
                match e {
                    Entry::Item(l, _) | Entry::Sub(l, _) => v.push(*l),
                    Entry::Act(l, _) => v.push(*l),
                    Entry::Sep => {}
                }
            }
        }
        names(&stage_menu::menu(k), &mut v);
        v
    };
    assert!(labels(Kind::Bitmap).contains(&"Swap Bitmap..."));
    // Edit (named for the editor), Edit with..., Swap Bitmap....
    let b = labels(Kind::Bitmap);
    let at = b.iter().position(|l| *l == "Edit").unwrap();
    assert_eq!(&b[at..at + 3], ["Edit", "Edit with...", "Swap Bitmap..."]);
    assert!(labels(Kind::Stage).contains(&"Snapping"));
    assert!(labels(Kind::Symbol).contains(&"Swap Symbol..."));
    assert!(!labels(Kind::Bitmap).contains(&"Create Shape Tween"));
}

/// Several things selected: static texts keep their menu, groups theirs with Edit Selected greyed,
/// clips and mixed kinds have menu 185, its Arrange greyed with a raw shape among them.
#[test]
fn several_selected_stage_menu_as_legacy() {
    use stage_menu::Kind;
    let script = r##"var d = fl.createDocument("timeline"), tl = d.getTimeline();
            function box(x) { d.addNewRectangle({left: x, top: 150, right: x + 40, bottom: 190}, 0, false, true); d.selectAll(); }
            function layer(n) { d.selectNone(); tl.layers[0].locked = true; tl.addNewLayer(n); }
            box(20); d.convertToSymbol("movie clip", "C1", "center");
            layer("c2"); box(80); d.convertToSymbol("movie clip", "C2", "center");
            layer("t1"); d.addNewText({left: 140, top: 160, right: 200, bottom: 180}, "one");
            layer("t2"); d.addNewText({left: 220, top: 160, right: 280, bottom: 180}, "two");
            layer("g1"); box(300); d.group();
            layer("g2"); box(420); d.group();
            layer("raw"); box(480); d.selectNone();
            for (var i = 0; i < tl.layers.length; i++) tl.layers[i].locked = false;"##;
    let out = ide_jsfl::run(script, Box::new(ide_jsfl::NoFiles));
    assert_eq!(out.error, None, "{}", out.output);
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.doc = out.documents[0].1.clone().into();
    // Layers, top first: raw, g2, g1, t2, t1, c2, c1.
    for (layers, kind, raw) in [
        ([5, 6], Kind::Several, false),
        ([3, 4], Kind::StaticText, false),
        ([1, 2], Kind::Group, false),
        ([4, 6], Kind::Several, false),
        ([0, 6], Kind::Several, true),
    ] {
        let s = app.session.as_mut().unwrap();
        s.selection = layers
            .iter()
            .map(|&layer| ide_render::ElementRef {
                layer,
                keyframe: 0,
                element: 0,
            })
            .collect();
        assert_eq!(app.stage_menu_kind(), kind, "{layers:?}");
        assert_eq!(app.raw_shape_selected(), raw, "{layers:?}");
    }
}

/// Convert to Symbol (F8) and Swap Symbol through the app: the dialogs open with legacy 5.5's
/// defaults and draw, the conversion selects the new instance, and Undo takes the symbol out of the
/// library again.
#[test]
fn convert_and_swap_symbol() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let pass = |app: &mut App| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    // Nothing selected: no dialog.
    app.run(&ctx, Command::ConvertToSymbol);
    assert!(app.convert_dialog.is_none());
    let s = app.session.as_mut().unwrap();
    let square = ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1);
    s.draw_shape("Rectangle", &square).unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    app.run(&ctx, Command::ConvertToSymbol);
    let d = app.convert_dialog.clone().expect("dialog open");
    assert_eq!(d.name, "Symbol 1");
    assert_eq!(d.kind, ide_command::symbol::Kind::MovieClip);
    pass(&mut app);
    let s = app.session.as_mut().unwrap();
    s.convert_to_symbol(&d.name, d.kind, d.reg, 1_794_250_000)
        .unwrap();
    assert_eq!(s.symbol_names(), ["Symbol 1"]);
    assert_eq!(s.selected_symbol().as_deref(), Some("Symbol 1"));
    // A second symbol from the instance, then swap the instance back to the first.
    s.convert_to_symbol("Outer", ide_command::symbol::Kind::Graphic, d.reg, 1)
        .unwrap();
    app.convert_dialog = None;
    app.run(&ctx, Command::SwapSymbol);
    assert_eq!(app.swap_dialog.as_deref(), Some("Outer"));
    pass(&mut app);
    let s = app.session.as_mut().unwrap();
    s.swap_symbol("Symbol 1").unwrap();
    assert_eq!(s.selected_symbol().as_deref(), Some("Symbol 1"));
    s.undo();
    s.undo();
    assert_eq!(s.symbol_names(), ["Symbol 1"]);
    s.undo();
    assert!(s.symbol_names().is_empty());
    assert!(
        s.doc
            .dom
            .symbols
            .as_ref()
            .is_none_or(|l| l.items.is_empty())
    );
}

/// Save As an uncompressed document: `foo.xfl` makes the folder `foo` with `foo.xfl` in
/// it and no `mimetype`; Save writes it back, dropping a deleted symbol's file; the
/// folder opens again.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn save_as_xfl_folder() {
    let tmp = std::env::temp_dir().join(format!("splashcraft-xfl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1),
    )
    .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        ide_command::symbol::Registration { col: 0, row: 0 },
        1,
    )
    .unwrap();
    app.save_to(&tmp.join("foo.xfl"), true);
    let dir = tmp.join("foo");
    assert!(dir.join("foo.xfl").is_file(), "{}", app.status);
    assert!(dir.join("DOMDocument.xml").is_file());
    assert!(dir.join("LIBRARY/Box.xml").is_file());
    assert!(!dir.join("mimetype").exists());
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.file.as_deref(), Some(dir.join("foo.xfl").as_path()));
    // Delete the symbol and its instance; Save writes the folder again.
    s.library_action(session::LibraryAction::Delete("Box".into()))
        .unwrap();
    let file = s.file.clone().unwrap();
    app.save_to(&file, false);
    assert!(!dir.join("LIBRARY/Box.xml").exists());
    assert!(dir.join("DOMDocument.xml").is_file());
    // Reopened from the folder: Save goes back to it.
    app.open_path(&dir);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.file.as_deref(), Some(dir.join("foo.xfl").as_path()));
    assert!(s.symbol_names().is_empty());
    let _ = std::fs::remove_dir_all(&tmp);
}

/// An uncompressed document is read by its `.xfl` wherever an FLA is: Open, Revert, the last
/// documents, external libraries, shared symbols' sources and the Project panel. One with a file
/// that can't be read isn't opened without it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn xfl_documents_by_their_marker() {
    let tmp = std::env::temp_dir().join(format!("splashcraft-xfl2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    assert!(app.save_to(&tmp.join("foo.xfl"), true));
    app.run(&ctx, Command::CloseAll);
    let marker = tmp.join("foo/foo.xfl");
    app.open_path(&marker);
    let s = app.session.as_mut().unwrap();
    assert_eq!((s.name.as_str(), s.stem()), ("foo.xfl", "foo"));
    assert_eq!(s.file.as_deref(), Some(marker.as_path()));
    // Save As offers it beside its folder.
    app.ask_save_as();
    let d = app.open.take().unwrap();
    assert_eq!(
        (d.save.as_deref(), d.dir.as_path()),
        (Some("foo.xfl"), tmp.as_path())
    );
    let s = app.session.as_mut().unwrap();
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 400, 400, 1, 1))
        .unwrap();
    app.revert();
    let s = app.session.as_ref().unwrap();
    assert!(!s.dirty && s.file.as_deref() == Some(marker.as_path()));
    assert!(s.renderer.selectable(&s.current().timeline, 0).is_empty());
    assert!(s.load_source(&marker.display().to_string()).is_ok());
    assert!(app.document_for(&marker).is_ok());
    app.open_external(&marker);
    assert_eq!(app.external.len(), 1);
    app.run(&ctx, Command::CloseAll);
    app.recents.last_open = vec![marker.clone()];
    for p in app.recents.last_open.clone() {
        app.open_path(&p);
    }
    assert_eq!(app.doc_count(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        app.run(&ctx, Command::CloseAll);
        let f = tmp.join("foo/PublishSettings.xml");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o0)).unwrap();
        // (Not when run as root, who can read it.)
        if std::fs::read(&f).is_err() {
            app.open_path(&marker);
            assert!(app.session.is_none());
            assert!(app.class_alert.take().is_some());
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Files dropped from the desktop: a picture is centred where it fell, without the question about
/// numbered pictures, a GIF and a BMP too; one that can't be read gives legacy 5.5's alert.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn files_dropped_from_the_desktop() {
    let tmp = std::env::temp_dir().join(format!("splashcraft-drop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut png = Vec::new();
    {
        let mut e = png::Encoder::new(&mut png, 60, 40);
        e.set_color(png::ColorType::Rgb);
        e.write_header()
            .unwrap()
            .write_image_data(&[200; 60 * 40 * 3])
            .unwrap();
    }
    for n in ["seq1.png", "seq2.png"] {
        std::fs::write(tmp.join(n), &png).unwrap();
    }
    std::fs::write(tmp.join("bad.png"), b"\x89PNG\r\n\x1a\nnothing here").unwrap();
    std::fs::write(tmp.join("bad.wav"), b"RIFFnothing").unwrap();
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.drop_file(&ctx, &tmp.join("seq1.png"), (266.0, 100.0));
    assert!(app.seq_ask.is_none() && app.class_alert.is_none());
    let s = app.session.as_ref().unwrap();
    let b = s.selection_bounds().unwrap();
    assert_eq!(b, [236.0, 80.0, 296.0, 120.0]);
    // Dropped: waits for the pointer's place, then falls in the middle of the view.
    app.stage.visible_center = Some((100.0, 100.0));
    app.take_dropped(&ctx, [tmp.join("seq2.png")].into_iter());
    assert_eq!(app.dropped.len(), 1);
    app.dropped[0].0 = -1.0;
    app.take_dropped(&ctx, std::iter::empty());
    assert!(app.dropped.is_empty());
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.selection_bounds().unwrap(), [70.0, 80.0, 130.0, 120.0]);
    app.drop_file(&ctx, &tmp.join("bad.png"), (0.0, 0.0));
    assert_eq!(
        app.class_alert.take().unwrap().0,
        "The import did not finish because an unknown error occurred"
    );
    app.drop_file(&ctx, &tmp.join("bad.wav"), (0.0, 0.0));
    assert_eq!(
        app.class_alert.take().unwrap().0,
        "One or more files were not imported because there were problems reading them."
    );
    // A WebAssembly module: its dialog.
    let module = include_bytes!("../../ide-wasm/tests/data/clib.wasm");
    std::fs::write(tmp.join("clib.wasm"), module).unwrap();
    app.drop_file(&ctx, &tmp.join("clib.wasm"), (0.0, 0.0));
    assert!(app.wasm_import.is_some());
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Properties ▸ W / H as legacy 5.5's panel does them: an instance scales about its registration
/// point (X and Y show it), locked or not; a group keeps its left and top.
#[test]
fn properties_size_keeps_the_panel_anchor() {
    use ide_command::symbol::{Kind, Registration};
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    // 50…150 × 50…110 px, no stroke.
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(1000, 1000, 3000, 2200, 1, 0),
    )
    .unwrap();
    let er = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![er];
    s.convert_to_symbol("Mid", Kind::MovieClip, Registration { col: 1, row: 1 }, 1)
        .unwrap();
    let er = s.selection[0];
    let p = s.path(er);
    assert_eq!(
        ide_command::transform::panel_anchor(&s.doc, &p),
        Some((100.0, 80.0))
    );
    // W 100 → 200, unlocked: legacy 5.5's m = 2,0,0,1,100,80, left 0.
    s.panel_resize(2.0, 1.0).unwrap();
    let m = ide_command::element(&s.doc, &p).map(ide_command::transform::panel_matrix);
    assert_eq!(m, Some([2.0, 0.0, 0.0, 1.0, 100.0, 80.0]));
    assert_eq!(
        ide_command::align::bounds(&s.doc, &p).map(|b| b[0] / 20.0),
        Some(0.0)
    );
    s.undo();
    // Locked: both by 1.5.
    s.panel_resize(1.5, 1.5).unwrap();
    let m = ide_command::element(&s.doc, &p).map(ide_command::transform::panel_matrix);
    assert_eq!(m, Some([1.5, 0.0, 0.0, 1.5, 100.0, 80.0]));
    // A group: its left and top stay (legacy 5.5: l 50, t 50, w 150).
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(1000, 1000, 3000, 2200, 1, 0),
    )
    .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    s.group_selection().unwrap();
    let group = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![group];
    let g = s.path(group);
    assert!(matches!(
        ide_command::element(&s.doc, &g),
        Some(ide_model::PageElement::Group(_))
    ));
    assert_eq!(
        ide_command::transform::panel_anchor(&s.doc, &g),
        Some((50.0, 50.0))
    );
    s.panel_resize(1.5, 1.0).unwrap();
    let b = ide_command::align::bounds(&s.doc, &g).unwrap();
    assert_eq!(b.map(|v| v / 20.0), [50.0, 50.0, 200.0, 110.0]);
}

/// Convert to Symbol's Folder and Advanced sections: one History step makes the symbol,
/// its linkage and guides, and the folder it goes into; Create New Symbol into an
/// existing folder opens the new symbol.
#[test]
fn convert_to_symbol_folder_and_advanced() {
    use ide_command::symbol::{Kind, Registration};
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1),
    )
    .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    let l = ide_command::library::ConvertLinkage {
        import_for_rs: true,
        class_name: "Symbol1".into(),
        url: "lib.swf".into(),
        ..Default::default()
    };
    let steps = s.history.done().len();
    s.convert_to_symbol_with(
        "Symbol 1",
        Kind::MovieClip,
        Some(Registration { col: 0, row: 0 }),
        &session::SymbolFolder::New("untitled folder 1".into()),
        &l,
        true,
        1,
    )
    .unwrap();
    assert_eq!(s.history.done().len(), steps + 1);
    assert_eq!(s.symbol_names(), ["untitled folder 1/Symbol 1"]);
    assert_eq!(
        s.selected_symbol().as_deref(),
        Some("untitled folder 1/Symbol 1")
    );
    let it = ide_command::library::symbol_item(&s.doc, "untitled folder 1/Symbol 1").unwrap();
    assert_eq!(it.linkage_import_for_rs, Some(true));
    assert_eq!(it.linkage_url.as_deref(), Some("lib.swf"));
    assert!(it.scale_grid_left.is_some());
    // The same name into the same folder is refused before anything changes.
    let err = s.convert_to_symbol_with(
        "Symbol 1",
        Kind::MovieClip,
        Some(Registration { col: 0, row: 0 }),
        &session::SymbolFolder::Existing("untitled folder 1".into()),
        &Default::default(),
        false,
        1,
    );
    assert!(err.is_err());
    assert_eq!(s.history.done().len(), steps + 1);
    s.undo();
    assert!(s.symbol_names().is_empty());
    assert!(!ide_command::library::is_folder(
        &s.doc,
        "untitled folder 1"
    ));
    s.redo();
    s.convert_to_symbol_with(
        "Sym 2",
        Kind::Graphic,
        None,
        &session::SymbolFolder::Existing("untitled folder 1".into()),
        &Default::default(),
        false,
        1,
    )
    .unwrap();
    assert_eq!(
        s.current().timeline,
        ide_render::TimelineRef::Symbol("untitled folder 1/Sym 2".into())
    );
}

/// Edit in place: the symbol drawn through its instance's matrix looks exactly like the
/// instance on the stage, drags land in the symbol's own coordinates, and leaving goes
/// back to the scene without recentring.
#[test]
fn edit_in_place() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1),
    )
    .unwrap();
    let er = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![er];
    s.convert_to_symbol(
        "Sym",
        ide_command::symbol::Kind::MovieClip,
        ide_command::symbol::Registration { col: 1, row: 1 },
        1,
    )
    .unwrap();
    // Turn and scale the instance.
    let (c, sn) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    s.edit(
        "Transform",
        ide_command::Command::SetMatrix {
            path: s.path(er),
            matrix: [1.5 * c, 1.5 * sn, -sn, c, 200.0, 100.0],
        },
    )
    .unwrap();
    let view = ide_render::View {
        width: 400,
        height: 300,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 4,
        background: ide_render::Rgba::new(255, 255, 255, 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let scene = s
        .renderer
        .render(&ide_render::TimelineRef::Scene(0), 0, &view);
    assert!(s.edit_in_place(er));
    let (depth, m) = s.in_place().unwrap();
    assert_eq!(depth, 0);
    let inside = s.renderer.render(
        &ide_render::TimelineRef::Symbol("Sym".into()),
        0,
        &ide_render::View { matrix: m, ..view },
    );
    let differ = scene
        .argb
        .iter()
        .zip(&inside.argb)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(differ, 0, "{differ} pixels differ");
    // The instance's registration point on the stage is the symbol's origin.
    let back = session::apply(session::invert(m), (200.0, 100.0));
    assert!(back.0.abs() < 1e-9 && back.1.abs() < 1e-9);
    // A drag of 15 screen points to the right, in the turned and scaled symbol (the
    // matrix is stored in 16.16 fixed point).
    s.zoom = 1.0;
    let (dx, dy) = s.local_delta(15.0, 0.0);
    assert!(
        (dx - 10.0 * c).abs() < 1e-3 && (dy + 15.0 * sn).abs() < 1e-3,
        "{dx} {dy}"
    );
    s.recentre = false;
    s.exit_to(0);
    assert!(s.in_place().is_none() && !s.recentre);
}

/// With a dialog open the keys are its: Enter is OK, Escape Cancel, and neither they nor
/// Delete reach the stage behind it.
#[test]
fn dialogs_take_the_keys() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    let square = ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1);
    s.draw_shape("Rectangle", &square).unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    let steps = s.history.done().len();
    let press = |app: &mut App, key: Option<egui::Key>| {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        input.events.extend(key.map(|key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }));
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    let spacing =
        |app: &App| ide_command::ViewSettings::of(&app.session.as_ref().unwrap().doc).grid_spacing;
    let before = spacing(&app);
    for (key, want) in [
        (egui::Key::Escape, before),
        (egui::Key::Enter, (33.0, 33.0)),
    ] {
        app.run(&ctx, Command::EditGrid);
        app.grid_dialog.as_mut().expect("open").grid_spacing = (33.0, 33.0);
        for _ in 0..3 {
            press(&mut app, None);
        }
        press(&mut app, Some(egui::Key::Delete));
        assert!(app.grid_dialog.is_some());
        press(&mut app, Some(key));
        press(&mut app, None);
        press(&mut app, None);
        assert!(app.grid_dialog.is_none(), "{key:?}");
        assert_eq!(spacing(&app), want, "{key:?}");
        let s = app.session.as_ref().unwrap();
        assert!(!s.playing, "Enter is not Play");
        assert_eq!(s.selection.len(), 1);
        assert_eq!(s.history.done().len(), steps, "Delete deletes nothing");
    }
    // None open: Delete is the stage's again.
    press(&mut app, Some(egui::Key::Delete));
    press(&mut app, None);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.history.done().len(), steps + 1);
}

/// A text field's handles dragged and double-clicked on the stage.
#[test]
fn text_handles_as_legacy() {
    use ide_command::text::Kind;
    for kind in [Kind::Static, Kind::Dynamic] {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = App::headless();
        app.run(&ctx, Command::New);
        let s = app.session.as_mut().unwrap();
        s.text_tool.field.kind = kind;
        s.text_new((150.0, 150.0), None).unwrap();
        s.text_type("text one");
        s.text_end();
        s.tool = session::Tool::Selection;
        let time = std::cell::Cell::new(0.0);
        // Draws a frame `after` seconds on; the handles' places, top left first.
        let frame = |app: &mut App, after: f64, events: Vec<egui::Event>| {
            time.set(time.get() + after);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 1800.0),
                )),
                time: Some(time.get()),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
            let mut at: Vec<egui::Pos2> = (out.shapes.iter())
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r)
                        if (r.rect.size() - egui::vec2(5.0, 5.0)).length() < 0.01
                            && r.fill != egui::Color32::TRANSPARENT =>
                    {
                        Some(r.rect.center())
                    }
                    _ => None,
                })
                .collect();
            at.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap());
            at
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let moved = egui::Event::PointerMoved;
        let text = |app: &App| -> ide_model::Text {
            let s = app.session.as_ref().unwrap();
            s.sized_text().expect("a field with handles").1.clone()
        };
        // Its box's left and top, width, height, and whether it extends.
        let geo = |app: &App| {
            let t = text(app);
            let m = t.matrix.as_ref().unwrap().get().unwrap().values();
            let (w, h) = (t.width.unwrap(), t.height.unwrap());
            (m[4], m[5], w, h, t.auto_expand == Some(true))
        };
        let steps = |app: &App| app.session.as_ref().unwrap().history.done().len();
        for _ in 0..3 {
            frame(&mut app, 0.1, vec![]);
        }
        // Drags handle `k` by stage pixels.
        let drag = |app: &mut App, k: usize, (dx, dy): (f32, f32)| {
            let z = app.session.as_ref().unwrap().local_zoom() as f32;
            let p = frame(app, 1.0, vec![])[k];
            frame(app, 0.1, vec![moved(p)]);
            frame(app, 0.1, vec![button(p, true)]);
            for i in 1..=4 {
                let q = p + egui::vec2(dx, dy) * z * (i as f32 / 4.0);
                frame(app, 0.1, vec![moved(q)]);
            }
            let q = p + egui::vec2(dx, dy) * z;
            frame(app, 0.1, vec![button(q, false)]);
            frame(app, 0.1, vec![]);
        };
        let double = |app: &mut App, p: egui::Pos2| {
            frame(app, 1.0, vec![moved(p)]);
            for on in [true, false, true, false] {
                frame(app, 0.05, vec![button(p, on)]);
            }
            frame(app, 0.05, vec![]);
        };
        let near = |a: f64, b: f64| (a - b).abs() < 0.11;
        let (x, y, w, h, auto) = geo(&app);
        assert!(auto);
        let n = steps(&app);
        let handles = frame(&mut app, 0.1, vec![]);
        if kind == Kind::Static {
            // Four; only the width changes.
            assert_eq!(handles.len(), 4, "{handles:?}");
            drag(&mut app, 3, (60.0, 40.0));
            let g = geo(&app);
            assert!(near(g.2, w + 60.0), "{g:?} {w}");
            assert_eq!((g.0, g.1, g.3, g.4), (x, y, h, false));
            assert_eq!(steps(&app), n + 1, "one step");
            drag(&mut app, 0, (-30.0, -20.0));
            let g = geo(&app);
            assert!(near(g.0, x - 30.0) && near(g.2, w + 90.0), "{g:?}");
            assert_eq!((g.1, g.3), (y, h));
            assert_eq!(steps(&app), n + 2);
            // Double-clicked: edited, all of it selected, its width as it was.
            let p = frame(&mut app, 0.1, vec![])[3];
            double(&mut app, p);
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.text_range(), Some((0, 8)));
            assert!(!geo(&app).4);
            // The white square, top right: the width follows the text.
            let at = frame(&mut app, 0.1, vec![]);
            assert_eq!(at.len(), 3, "the others black");
            double(&mut app, egui::pos2(at[2].x, at[0].y));
            let g = geo(&app);
            assert!(g.4 && near(g.2, w), "{g:?} {w}");
            // And never back.
            let at = frame(&mut app, 0.1, vec![]);
            double(&mut app, egui::pos2(at[2].x, at[0].y));
            assert!(geo(&app).4);
        } else {
            assert_eq!(handles.len(), 8, "{handles:?}");
            drag(&mut app, 7, (50.0, 40.0));
            let g = geo(&app);
            assert!(near(g.2, w + 50.0) && near(g.3, h + 40.0), "{g:?}");
            assert!(!g.4);
            assert_eq!(steps(&app), n + 1);
            // The left side, the top, the top left corner: the other side stays.
            drag(&mut app, 3, (-40.0, 0.0));
            drag(&mut app, 1, (0.0, -25.0));
            drag(&mut app, 0, (20.0, 10.0));
            let g = geo(&app);
            assert!(near(g.0, x - 20.0) && near(g.1, y - 15.0), "{g:?}");
            assert!(near(g.2, w + 70.0) && near(g.3, h + 55.0), "{g:?}");
            // Never lower than the text.
            drag(&mut app, 1, (0.0, 200.0));
            let g = geo(&app);
            assert!(near(g.3, h) && near(g.1, y + 40.0), "{g:?}");
            // Double-clicked: the width follows the text, the height stays.
            drag(&mut app, 6, (0.0, 30.0));
            let p = frame(&mut app, 0.1, vec![])[7];
            let n = steps(&app);
            double(&mut app, p);
            let g = geo(&app);
            assert!(g.4 && near(g.2, w) && near(g.3, h + 30.0), "{g:?}");
            assert!(app.session.as_ref().unwrap().text_edit.is_none());
            assert_eq!(steps(&app), n + 1);
        }
    }
}

/// A value dragged in Properties is one History step, and so is one typed there.
#[test]
fn one_step_per_value() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.text_new((52.0, 62.0), None).unwrap();
    s.text_type("Hello");
    s.text_end();
    // Draws a frame; where the text `find` is.
    let frame = |app: &mut App, events: Vec<egui::Event>, find: &str| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 1800.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == find => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
    };
    let moved = egui::Event::PointerMoved;
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let attrs = |app: &App| {
        let s = app.session.as_ref().unwrap();
        match ide_command::element(&s.doc, &s.path(s.selection[0])) {
            Some(ide_model::PageElement::Text(t)) => ide_command::text::chars(t)[0].1.clone(),
            other => panic!("{other:?}"),
        }
    };
    let steps = |app: &App| app.session.as_ref().unwrap().history.done().len();
    for _ in 0..3 {
        frame(&mut app, vec![], "");
    }
    let (first, start) = (steps(&app), attrs(&app).size);
    // The size dragged, twice.
    let label = frame(&mut app, vec![], "Size").expect("the size");
    let at = egui::pos2(label.x + 60.0, label.y);
    for drag in 1..=2 {
        frame(&mut app, vec![moved(at)], "");
        frame(&mut app, vec![], "");
        frame(&mut app, vec![button(at, true)], "");
        let mut seen = Vec::new();
        for k in 1..8 {
            let p = at + egui::vec2(k as f32 * 12.0, 0.0);
            frame(&mut app, vec![moved(p)], "");
            seen.push(attrs(&app).size);
        }
        frame(
            &mut app,
            vec![button(at + egui::vec2(84.0, 0.0), false)],
            "",
        );
        frame(&mut app, vec![moved(at)], "");
        seen.dedup();
        assert!(seen.len() > 2, "changed as it was dragged: {seen:?}");
        assert_eq!(steps(&app), first + drag, "one step each");
    }
    // The link, typed a letter at a time.
    let label = frame(&mut app, vec![], "Link").expect("the link");
    let at = egui::pos2(label.x + 80.0, label.y);
    frame(&mut app, vec![moved(at)], "");
    frame(&mut app, vec![], "");
    frame(&mut app, vec![button(at, true)], "");
    frame(&mut app, vec![button(at, false)], "");
    for t in ["a", ".", "b"] {
        frame(&mut app, vec![egui::Event::Text(t.into())], "");
        frame(&mut app, vec![], "");
    }
    assert_eq!(attrs(&app).url.as_deref(), Some("a.b"));
    assert_eq!(steps(&app), first + 3);
    let s = app.session.as_mut().unwrap();
    s.undo();
    assert_eq!(attrs(&app).url, None);
    let s = app.session.as_mut().unwrap();
    s.undo();
    s.undo();
    assert_eq!(attrs(&app).size, start);
}

/// Menus and shortcuts as probed: Save and Revert, Remove Transform and Optimize…, Project, and the
/// bottom panels, hidden when chosen again.
#[test]
fn probed_menus_and_shortcuts() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let frame = |app: &mut App, modifiers: egui::Modifiers, key: Option<egui::Event>| {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        input.events.push(egui::Event::ModifiersChanged(modifiers));
        input.events.extend(key);
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    let key = |key, modifiers| {
        Some(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        })
    };
    // A new document can be saved, not reverted; a saved one only once changed.
    let state = |app: &App| {
        (
            app.menu_enabled("File", "Save"),
            app.menu_enabled("File", "Revert"),
        )
    };
    let s = app.session.as_mut().unwrap();
    s.dirty = false;
    assert_eq!(state(&app), (true, false));
    app.session.as_mut().unwrap().file = Some("/tmp/a.fla".into());
    assert_eq!(state(&app), (false, false));
    app.session.as_mut().unwrap().dirty = true;
    assert_eq!(state(&app), (true, true));
    // Remove Transform on a turned instance.
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewRectangle({left: 100, top: 100, right: 200, bottom: 160}, 0);\n\
             d.selectAll();\n\
             d.convertToSymbol('movie clip', 'mc', 'top left');\n\
             d.rotateSelection(30);",
    )
    .unwrap();
    s.selection = s.renderer.selectable(&s.current().timeline.clone(), 0);
    let turned = |app: &App| {
        let s = app.session.as_ref().unwrap();
        match ide_command::element(&s.doc, &s.path(s.selection[0])) {
            Some(ide_model::PageElement::SymbolInstance(i)) => {
                Some(i.matrix.as_ref()?.get()?.values()[1])
            }
            _ => None,
        }
    };
    assert!(turned(&app).is_some_and(|b| b > 0.4));
    let cs = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    frame(&mut app, cs, key(egui::Key::Z, cs));
    frame(&mut app, egui::Modifiers::NONE, None);
    assert_eq!(turned(&app), Some(0.0));
    // Project, shown and hidden.
    let project = dock::Pane::Panel("PROJECT".into());
    let shift = egui::Modifiers::SHIFT;
    for shown in [true, false] {
        frame(&mut app, shift, key(egui::Key::F8, shift));
        frame(&mut app, egui::Modifiers::NONE, None);
        assert_eq!(app.pane_showing(&project), shown);
        assert!(app.convert_dialog.is_none());
    }
    // Output, shown and hidden.
    let before = app.pane_showing(&dock::Pane::Output);
    assert!(!before);
    for shown in [true, false, true] {
        app.run(&ctx, Command::ShowBottom(1));
        assert_eq!(app.pane_showing(&dock::Pane::Output), shown);
        assert_eq!(app.menu_checked("Window", "Output"), shown);
    }
    // Optimize… on a shape (the platform sends the key as Copy).
    let s = app.session.as_mut().unwrap();
    s.draw_shape("Oval", &ide_geom::ops::rect(6000, 400, 8000, 1400, 1, 1))
        .unwrap();
    let all = s.renderer.selectable(&s.current().timeline.clone(), 0);
    s.selection = vec![*all.last().unwrap()];
    let cas = cs | egui::Modifiers::ALT;
    frame(&mut app, cas, Some(egui::Event::Copy));
    frame(&mut app, egui::Modifiers::NONE, None);
    assert!(app.shape_dialog.is_some());
    assert!(app.session.as_ref().unwrap().frame_clip.is_empty());
}

/// Library ▸ Duplicate…, Move to… and the answers to a name that is taken, a paste of one too;
/// several items placed on the stage.
#[test]
fn library_dialogs() {
    use ide_command::library as L;
    use session::{LibraryAction, SymbolFolder};
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var L = fl.getDocumentDOM().library;\n\
             L.newFolder('F1'); L.addNewItem('button', 'F1/A');\n\
             L.addNewItem('movie clip', 'A'); L.addNewItem('movie clip', 'B');",
    )
    .unwrap();
    // Duplicate Symbol: in its own folder, its own type; one step.
    app.run(&ctx, Command::LibraryDuplicate("F1/A".into()));
    let d = app.convert_dialog.take().unwrap();
    assert_eq!(d.name, "A copy");
    assert_eq!(d.kind, ide_command::symbol::Kind::Button);
    assert_eq!(d.folder, SymbolFolder::Existing("F1".into()));
    let s = app.session.as_mut().unwrap();
    let steps = s.history.done().len();
    s.duplicate_symbol_as("F1/A", "Z", d.kind, &d.folder, &d.linkage, d.scale9)
        .unwrap();
    assert_eq!(s.history.done().len(), steps + 1);
    assert_eq!(s.selected_item.as_deref(), Some("F1/Z"));
    // Move to… a new folder: one step; a name taken there asks.
    let mv = |f: &str, n: &str, r| {
        Command::Library(LibraryAction::MoveToFolder(f.into(), vec![n.into()], r))
    };
    app.run(&ctx, mv("New", "B", false));
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.history.done().len(), steps + 2);
    assert!(L::symbol_item(&s.doc, "New/B").is_some());
    app.run(&ctx, Command::LibraryMoveAsk("F1".into(), vec!["A".into()]));
    assert_eq!(app.move_ask.take().unwrap().2, L::Conflict::Keep);
    app.run(&ctx, mv("F1", "A", true));
    let s = app.session.as_ref().unwrap();
    let kind = |s: &session::Session, n: &str| {
        L::symbol_item(&s.doc, n).map(|i| i.symbol_type.clone().unwrap_or_default())
    };
    assert_eq!(kind(s, "F1/A").as_deref(), Some(""));
    assert_eq!(kind(s, "A"), None);
    // A paste of another document's F1/A asks.
    let mut other = ide_model::Document::new_blank("o");
    let c = L::new_folder(&other, Some("F1"), 1).unwrap().0;
    ide_command::apply(&mut other, &c).unwrap();
    let graphic = ide_command::symbol::Kind::Graphic;
    let c = L::new_symbol(&other, Some("F1/A"), graphic, 1).unwrap().0;
    ide_command::apply(&mut other, &c).unwrap();
    app.run(
        &ctx,
        Command::LibraryPaste(DocRef(Arc::new(other)), vec!["F1/A".into()]),
    );
    assert!(app.lib_conflict.take().is_some());
    // Two dropped on the stage: at one point, both selected, one step.
    let s = app.session.as_mut().unwrap();
    s.exit_to(0);
    let steps = s.history.done().len();
    s.add_items_to_stage(&["F1/A".into(), "F1".into(), "New/B".into()], (100.0, 50.0))
        .unwrap();
    assert_eq!(s.selection.len(), 2);
    assert_eq!(s.history.done().len(), steps + 1);
    let at: Vec<[f64; 6]> = (s.selection.iter())
        .filter_map(|&e| {
            let e = ide_command::element(&s.doc, &s.path(e))?;
            ide_command::element_matrix(e)
        })
        .collect();
    assert_eq!(at.len(), 2);
    assert_eq!(at[0], at[1]);
}

/// The layer menu's Show All shows and unlocks every layer, one step.
#[test]
fn show_all_unlocks() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var t = fl.getDocumentDOM().getTimeline();\n\
             t.addNewLayer('L'); t.addNewLayer('H');\n\
             t.layers[0].visible = false; t.layers[1].locked = true;",
    )
    .unwrap();
    let flags = |s: &session::Session| {
        let l = s.timeline().unwrap().layers.as_ref().unwrap();
        let hidden = l.iter().filter(|l| l.visible == Some(false)).count();
        (hidden, l.iter().filter(|l| l.locked == Some(true)).count())
    };
    assert_eq!(flags(s), (1, 1));
    let steps = s.history.done().len();
    s.layer_action(session::LayerAction::ShowAll).unwrap();
    assert_eq!(flags(s), (0, 0));
    assert_eq!(s.history.done().len(), steps + 1);
    assert_eq!(s.history.done().last().unwrap().label, "Show All Layers");
    s.undo();
    assert_eq!(flags(s), (1, 1));
}

/// Advanced Smooth's Preview: the stage follows the dialog, OK keeps what is previewed as the one
/// step, Cancel takes it back.
#[test]
fn advanced_smooth_preview() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewOval({left: 100, top: 100, right: 250, bottom: 220}, false, false);\n\
             d.addNewRectangle({left: 200, top: 150, right: 330, bottom: 280}, 0);\n\
             d.selectAll();",
    )
    .unwrap();
    s.selection = s.renderer.selectable(&s.current().timeline.clone(), 0);
    let steps = s.history.done().len();
    let doc0 = format!("{:?}", s.doc.dom);
    let at = |strength| ide_command::ShapeOp::AdvancedSmooth {
        below: Some(100.0),
        above: None,
        strength,
    };
    let done = |app: &App| {
        let s = app.session.as_ref().unwrap();
        (
            s.history.done().len() - steps,
            format!("{:?}", s.doc.dom) == doc0,
        )
    };
    app.run(&ctx, Command::AdvancedSmoothDialog);
    assert!(app.adv_preview_on);
    app.shape_preview(at(50.0), true);
    assert_eq!(done(&app), (1, false));
    app.shape_preview(at(80.0), true);
    assert_eq!(done(&app), (1, false));
    app.shape_preview(at(80.0), false);
    assert_eq!(done(&app), (0, true));
    app.shape_preview(at(80.0), true);
    app.advanced_shape_ok(at(80.0));
    assert_eq!(done(&app), (1, false));
    assert!(app.optimize_preview.is_none() && app.adv_dialog.is_none());
}

/// A motion tween's span menu: Copy Motion on the whole span, not one frame of it; Insert Blank
/// Keyframe on neither.
#[test]
fn span_menu_greying() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewRectangle({left: 100, top: 100, right: 200, bottom: 160}, 0);\n\
             d.selectAll();\n\
             d.convertToSymbol('movie clip', 'mc', 'top left');\n\
             d.getTimeline().insertFrames(29);",
    )
    .unwrap();
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::MotionTween).unwrap();
    assert!(s.on_motion());
    for (frames, copy) in [((4, 5), false), ((0, 30), true)] {
        s.frame_sel = Some(session::FrameSel {
            layers: (0, 0),
            frames,
        });
        assert_eq!(s.frame_action_enabled(FrameAction::CopyMotion), copy);
        assert!(!s.frame_action_enabled(FrameAction::InsertBlankKeyframe));
    }
    // With the instance selected on the stage instead.
    s.frame_sel = None;
    assert!(s.frame_action_enabled(FrameAction::CopyMotion));
}

/// A press of the mouse and a stay in a text field are one gesture each.
#[test]
fn gestures() {
    let ctx = egui::Context::default();
    let mut g = Gesture::default();
    let mut text = String::new();
    let mut frame = |events: Vec<egui::Event>, focus: Option<bool>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut k = None;
        let mut out = ctx.run_ui(input, |ui| {
            let r = ui.text_edit_singleline(&mut text);
            match focus {
                Some(true) => r.request_focus(),
                Some(false) => r.surrender_focus(),
                None => {}
            }
            k = g.now(ui.ctx());
        });
        out.textures_delta.clear();
        k
    };
    let at = egui::pos2(500.0, 500.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    assert_eq!(frame(vec![], None), None);
    let a = frame(vec![egui::Event::PointerMoved(at), button(true)], None);
    assert!(a.is_some());
    assert_eq!(frame(vec![], None), a);
    assert_eq!(frame(vec![button(false)], None), a, "the release too");
    assert_eq!(frame(vec![], None), None);
    let b = frame(vec![button(true)], None);
    assert!(b.is_some() && b != a, "another press");
    frame(vec![button(false)], None);
    frame(vec![], Some(true));
    let c = frame(vec![], None);
    assert!(c.is_some() && c != b);
    assert_eq!(frame(vec![], None), c);
    assert_eq!(frame(vec![], Some(false)), c, "what leaving it applies");
    assert_eq!(frame(vec![], None), None);
}

/// View ▸ Grid and Snapping: toggles are kept in the document but are no History step;
/// drawing snaps to the grid and to other shapes' corners; the grid shows on the stage
/// under the artwork.
#[test]
fn grid_and_snapping() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.run(&ctx, Command::ToggleView(ViewToggle::SnapToGrid));
    app.run(&ctx, Command::ToggleView(ViewToggle::ShowGrid));
    let s = app.session.as_mut().unwrap();
    assert!(s.history.done().is_empty(), "no History step");
    assert!(s.dirty);
    let mut v = ide_command::ViewSettings::of(&s.doc);
    assert!(v.grid_snap && v.grid_visible && v.objects_snap);
    v.grid_spacing = (40.0, 40.0);
    s.set_view(v);
    s.zoom = 1.0;
    let sn = s.snapper(&[]);
    assert_eq!(sn.snap((89.0, 131.0), s.snap_reach()), (80.0, 131.0));
    // A square's corner wins over the grid.
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(1300, 1300, 2300, 2300, 1, 1),
    )
    .unwrap();
    let sn = s.snapper(&[]);
    assert_eq!(sn.snap((112.0, 118.0), s.snap_reach()), (115.0, 115.0));
    // The grid on the stage, the square over it.
    let v = ide_command::ViewSettings::of(&s.doc);
    let view = ide_render::View {
        width: 200,
        height: 200,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 1,
        background: ide_render::Rgba::new(200, 200, 200, 255),
        stage: Some((550.0, 400.0, ide_render::Rgba::new(255, 255, 255, 255))),
        matrix: ide_render::IDENTITY,
        grid: Some((40.0, 40.0, ide_render::Rgba::new(0x94, 0x94, 0x94, 255))),
        pixel_grid: None,
    };
    assert_eq!(v.grid_color, "#949494");
    let img = s
        .renderer
        .render(&ide_render::TimelineRef::Scene(0), 0, &view);
    let px = |x: usize, y: usize| img.argb[y * 200 + x] & 0xFF_FFFF;
    assert_eq!(px(40, 10), 0x94_9494, "grid line");
    assert_eq!(px(30, 10), 0xFF_FFFF, "stage");
    assert_ne!(px(80, 100), 0x94_9494, "the square covers the grid");
}

/// Timeline editing through the app: frames and keyframes on the selected cells, a
/// classic tween (raw shapes become Tween symbols), Undo, and layers added, renamed and
/// deleted; the panels draw throughout.
#[test]
fn timeline_editing() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let pass = |app: &mut App| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    let spans = |app: &App, li: usize| -> Vec<(u32, u32, Option<String>)> {
        let s = app.session.as_ref().unwrap();
        let l = s
            .timeline()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .nth(li)
            .unwrap();
        l.frames
            .iter()
            .flat_map(|f| f.iter())
            .map(|f| (f.index.unwrap_or(0), f.duration(), f.tween_type.clone()))
            .collect()
    };
    let s = app.session.as_mut().unwrap();
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1),
    )
    .unwrap();
    // F6 on frame 10, past the layer's end.
    s.select_frames((0, 0), (9, 10));
    app.run(&ctx, Command::Frames(FrameAction::InsertKeyframe));
    assert_eq!(spans(&app, 0), [(0, 9, None), (9, 1, None)]);
    pass(&mut app);
    // A classic tween from frame 1.
    app.session.as_mut().unwrap().select_frames((0, 0), (0, 1));
    app.run(&ctx, Command::Frames(FrameAction::ClassicTween));
    assert_eq!(spans(&app, 0)[0].2.as_deref(), Some("motion"));
    assert_eq!(
        app.session.as_ref().unwrap().symbol_names(),
        ["Tween 1", "Tween 2"]
    );
    pass(&mut app);
    app.run(&ctx, Command::Undo);
    assert!(app.session.as_ref().unwrap().symbol_names().is_empty());
    // F5 inserts frames, Shift+F5 removes them.
    app.session.as_mut().unwrap().select_frames((0, 0), (2, 5));
    app.run(&ctx, Command::Frames(FrameAction::InsertFrame));
    assert_eq!(spans(&app, 0), [(0, 12, None), (12, 1, None)]);
    app.run(&ctx, Command::Frames(FrameAction::RemoveFrames));
    assert_eq!(spans(&app, 0), [(0, 9, None), (9, 1, None)]);
    // Copy frames 1-3 and paste them past the end (the last span reaches them first).
    app.session.as_mut().unwrap().select_frames((0, 0), (0, 3));
    app.run(&ctx, Command::Frames(FrameAction::CopyFrames));
    app.session
        .as_mut()
        .unwrap()
        .select_frames((0, 0), (14, 15));
    app.run(&ctx, Command::Frames(FrameAction::PasteFrames));
    assert_eq!(spans(&app, 0), [(0, 9, None), (9, 5, None), (14, 3, None)]);
    assert_eq!(
        app.session.as_ref().unwrap().frame_sel.map(|x| x.frames),
        // The selection stays as it was.
        Some((14, 15))
    );
    app.run(&ctx, Command::Undo);
    // Dragging the keyframe at frame 10 to frame 6: the frames after it follow it.
    let s = app.session.as_mut().unwrap();
    s.select_frames((0, 0), (9, 10));
    s.move_frames(0, -4).unwrap();
    assert_eq!(spans(&app, 0), [(0, 5, None), (5, 5, None)]);
    app.run(&ctx, Command::Undo);
    // A new layer above, as long as the timeline; renamed; deleted.
    app.run(
        &ctx,
        Command::Layer(session::LayerAction::New(ide_command::layers::Kind::Normal)),
    );
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.selected_layer, Some(0));
    assert_eq!(spans(&app, 0), [(0, 10, None)]);
    pass(&mut app);
    let s = app.session.as_mut().unwrap();
    s.layer_action(session::LayerAction::Set(
        0,
        ide_command::layers::Prop::Name("Top".into()),
    ))
    .unwrap();
    let name = |app: &App, i: usize| {
        let s = app.session.as_ref().unwrap();
        let l = s
            .timeline()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .nth(i)
            .unwrap();
        l.name.clone().unwrap_or_default()
    };
    assert_eq!(name(&app, 0), "Top");
    assert_eq!(name(&app, 1), "Layer 1");
    app.run(&ctx, Command::Layer(session::LayerAction::Delete));
    assert_eq!(name(&app, 0), "Layer 1");
    pass(&mut app);
}

/// R, O and B shared by two tools, and Tab selection, as legacy 5.5.
#[test]
fn shared_tool_keys_and_tab() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let pass = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    let key = |k: egui::Key, shift: bool| egui::Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers {
            shift,
            ..Default::default()
        },
    };
    pass(&mut app, vec![]);
    let tool = |app: &App| app.session.as_ref().unwrap().tool;
    use session::Tool as T;
    let mut seen = Vec::new();
    for k in [
        egui::Key::R,
        egui::Key::R,
        egui::Key::V,
        egui::Key::R,
        egui::Key::O,
        egui::Key::O,
        egui::Key::R,
        egui::Key::B,
        egui::Key::B,
    ] {
        pass(&mut app, vec![key(k, false)]);
        seen.push(tool(&app));
    }
    assert_eq!(
        seen,
        [
            T::Rectangle,
            T::RectanglePrimitive,
            T::Selection,
            T::RectanglePrimitive,
            T::Oval,
            T::OvalPrimitive,
            T::RectanglePrimitive,
            T::Brush,
            T::SprayBrush,
        ]
    );
    // Tab: the instance and the text, not the raw shape.
    app.session
        .as_mut()
        .unwrap()
        .run_jsfl(
            "var d = fl.getDocumentDOM();\n\
                 d.addNewRectangle({left: 0, top: 0, right: 80, bottom: 60}, 0);\n\
                 d.selectAll();\n\
                 d.convertToSymbol('movie clip', 'Box', 'top left');\n\
                 d.selectNone();\n\
                 d.addNewRectangle({left: 40, top: 100, right: 120, bottom: 140}, 0);\n\
                 d.addNewText({left: 340, top: 50, right: 440, bottom: 70}, 'Hello');",
        )
        .unwrap();
    pass(&mut app, vec![key(egui::Key::V, false)]);
    app.session.as_mut().unwrap().selection.clear();
    let selected = |app: &App| {
        let s = app.session.as_ref().unwrap();
        s.selection
            .iter()
            .map(|er| match ide_command::element(&s.doc, &s.path(*er)) {
                Some(ide_model::PageElement::Text(_)) => "text",
                Some(ide_model::PageElement::SymbolInstance(_)) => "instance",
                _ => "other",
            })
            .collect::<Vec<_>>()
    };
    pass(&mut app, vec![key(egui::Key::Tab, false)]);
    assert_eq!(selected(&app), ["instance"]);
    pass(&mut app, vec![key(egui::Key::Tab, false)]);
    assert_eq!(selected(&app), ["text"]);
    pass(&mut app, vec![key(egui::Key::Tab, true)]);
    assert_eq!(selected(&app), ["instance"]);
}

/// The Text menu's shortcuts while a field is edited: they change the selected
/// characters (or the whole field's paragraphs) and editing goes on; Ctrl+Shift+B is
/// bold, not Break Apart.
#[test]
fn text_shortcuts() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let pass = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    let chord = |k: egui::Key, shift: bool, alt: bool| egui::Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers {
            shift,
            alt,
            ctrl: true,
            command: true,
            ..Default::default()
        },
    };
    app.run(&ctx, Command::Tool(session::Tool::Text));
    pass(&mut app, vec![]);
    app.session
        .as_mut()
        .unwrap()
        .text_new((50.0, 60.0), None)
        .unwrap();
    pass(&mut app, vec![egui::Event::Text("Hello".into())]);
    let attrs = |app: &App| -> Vec<ide_model::element::TextAttrs> {
        let s = app.session.as_ref().unwrap();
        let t = s.edited_text().expect("still editing").clone();
        ide_command::text::chars(&t)
            .into_iter()
            .map(|c| c.1)
            .collect()
    };
    // Select "llo", then letter spacing up twice and right alignment.
    app.session.as_mut().unwrap().text_caret(2, false);
    app.session.as_mut().unwrap().text_caret(5, true);
    pass(&mut app, vec![chord(egui::Key::ArrowRight, false, true)]);
    pass(&mut app, vec![chord(egui::Key::ArrowRight, false, true)]);
    pass(&mut app, vec![chord(egui::Key::R, true, false)]);
    let a = attrs(&app);
    assert_eq!(a[0].letter_spacing, None);
    assert_eq!(a[4].letter_spacing, Some(1.0));
    assert_eq!(a[4].alignment.as_deref(), Some("right"));
    pass(&mut app, vec![chord(egui::Key::ArrowUp, false, true)]);
    assert_eq!(attrs(&app)[4].letter_spacing, None);
    // Ctrl+Shift+B is Bold (the family's bold face; without fonts here, nothing), not
    // Break Apart: no step, still editing.
    let steps = app.session.as_ref().unwrap().history.done().len();
    pass(&mut app, vec![chord(egui::Key::B, true, false)]);
    assert_eq!(app.session.as_ref().unwrap().history.done().len(), steps);
    assert!(app.session.as_ref().unwrap().text_edit.is_some());
}

/// The Text tool through the app: a click makes a field that takes typing (through the
/// stage's key events) and becomes one History step when editing ends; an empty one is
/// dropped; editing an existing field changes it in place.
#[test]
fn text_tool() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let pass = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    let key = |k: egui::Key| egui::Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    let texts = |app: &App| -> Vec<String> {
        let s = app.session.as_ref().unwrap();
        let l = s
            .timeline()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap();
        l.frames
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .elements
            .iter()
            .flat_map(|e| e.iter())
            .filter_map(|e| match e {
                ide_model::PageElement::Text(t) => Some(t.plain_text()),
                _ => None,
            })
            .collect()
    };
    app.run(&ctx, Command::Tool(session::Tool::Text));
    pass(&mut app, vec![]);
    // An empty field goes away.
    app.session
        .as_mut()
        .unwrap()
        .text_new((10.0, 10.0), None)
        .unwrap();
    app.session.as_mut().unwrap().text_end();
    assert!(texts(&app).is_empty());
    assert!(app.session.as_ref().unwrap().history.done().is_empty());
    // Typed through the stage.
    app.session
        .as_mut()
        .unwrap()
        .text_new((50.0, 60.0), None)
        .unwrap();
    pass(&mut app, vec![egui::Event::Text("Helo".into())]);
    pass(
        &mut app,
        vec![key(egui::Key::ArrowLeft), egui::Event::Text("l".into())],
    );
    pass(
        &mut app,
        vec![
            key(egui::Key::End),
            key(egui::Key::Enter),
            egui::Event::Text("x".into()),
        ],
    );
    assert_eq!(texts(&app), ["Hello\rx"]);
    pass(&mut app, vec![key(egui::Key::Escape)]);
    let s = app.session.as_ref().unwrap();
    assert!(s.text_edit.is_none());
    // A step each run of typing (legacy 5.5): "Helo", "l", "\rx".
    assert_eq!(s.history.done().len(), 3);
    let t = match ide_command::element(&s.doc, &s.path(s.selection[0])) {
        Some(ide_model::PageElement::Text(t)) => t.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(t.auto_expand, Some(true));
    assert_eq!(t.height, Some(26.0));
    assert_eq!(
        t.matrix.as_ref().unwrap().get().unwrap().values()[4..],
        [52.0, 62.0]
    );
    // The Text tool's own colour, black, not the toolbar fill: left out as legacy 5.5 does.
    let attrs = ide_command::text::chars(&t)[0].1.clone();
    assert_eq!(attrs.fill_color, None);
    // The Selection tool picks the field anywhere in its box, not only on the glyphs:
    // right of the short second line.
    {
        let s = app.session.as_mut().unwrap();
        let er = s.selection[0];
        let tl = s.current().timeline.clone();
        let view = ide_render::View::stage(&s.doc);
        let (w, h) = (t.width.unwrap(), t.height.unwrap());
        let at = (52.0 + w - 1.0, 62.0 + h - 3.0);
        assert_eq!(s.renderer.hit(&tl, 0, &view, at), Some(er));
        assert_eq!(s.renderer.hit(&tl, 0, &view, (52.0 + w + 8.0, at.1)), None);
    }
    // Edited again: one more step.
    let s = app.session.as_ref().unwrap();
    let path = s.path(s.selection[0]);
    let s = app.session.as_mut().unwrap();
    s.text_begin(path, 0);
    // Double-click selects a word.
    s.text_select_word(2);
    assert_eq!(s.text_range(), Some((0, 5)));
    s.text_type("Bye");
    s.text_end();
    assert_eq!(texts(&app), ["Bye\rx"]);
    assert_eq!(app.session.as_ref().unwrap().history.done().len(), 4);
    // The handle: a fixed width, one more step.
    let s = app.session.as_mut().unwrap();
    let path = s.path(s.selection[0]);
    s.text_begin(path.clone(), 0);
    s.text_set_size(80.0, Some(200.0));
    s.text_end();
    let Some(ide_model::PageElement::Text(t)) = ide_command::element(&s.doc, &path) else {
        panic!()
    };
    assert_eq!((t.auto_expand, t.width), (None, Some(80.0)));
    // Static text: the height stays its text's.
    assert_eq!(t.height, Some(26.0));
    assert_eq!(s.history.done().len(), 5);
    // Dynamic text: the handle sets its height too; it stays when typing and grows
    // past it only when the text needs more, and goes no shorter than the text.
    let mut field = ide_command::text::Field::of(t);
    field.kind = ide_command::text::Kind::Dynamic;
    s.text_begin(path.clone(), 0);
    s.text_field(&field);
    s.text_set_size(80.0, Some(200.0));
    s.text_type("a");
    let height = |s: &session::Session| s.edited_text().unwrap().height;
    assert_eq!(height(s), Some(200.0));
    s.text_set_size(80.0, Some(5.0));
    assert_eq!(height(s), Some(26.0));
    s.text_end();
    assert_eq!(s.history.done().len(), 6);
    app.run(&ctx, Command::Undo);
    app.run(&ctx, Command::Undo);
    app.run(&ctx, Command::Undo);
    assert_eq!(texts(&app), ["Hello\rx"]);
    // Back through the runs of typing.
    app.run(&ctx, Command::Undo);
    assert_eq!(texts(&app), ["Hello"]);
    app.run(&ctx, Command::Undo);
    assert_eq!(texts(&app), ["Helo"]);
    app.run(&ctx, Command::Undo);
    assert!(texts(&app).is_empty());
}

/// The Welcome Screen's Create New makes the type's document; a template category opens
/// New from Template; On launch ▸ Last Documents Open's list is kept on quitting.
#[test]
fn welcome_screen_and_last_documents() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.welcome(&ctx, welcome::Pick::New(1));
    let s = app.session.as_ref().unwrap();
    assert_eq!(new_document::type_of(&s.doc).name, "ActionScript 2.0");
    app.welcome(&ctx, welcome::Pick::Category(0));
    assert!(app.new_doc.is_some());
    app.new_doc = None;
    app.welcome(&ctx, welcome::Pick::New(7));
    assert!(app.new_doc.is_some(), "Class asks for its name");
    let dir = std::env::temp_dir().join(format!("splashcraft-last-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.fla");
    app.save_to(&f, false);
    app.request_quit(&ctx);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(app.recents.last_open, vec![f]);
}

/// Edit in New Window: a second tab `<name>:2` on the symbol's own timeline, sharing the document:
/// an edit there shows in the first tab, History is one, both are changed; closing the second asks
/// nothing.
/// Edit ▸ Keyboard Shortcuts: a set in use moves a key from one command to another, in
/// the menus and on the keyboard.
#[test]
fn shortcut_set_in_use() {
    let mut set = shortcuts::Set::default();
    set.keys.insert("Edit ▸ Copy".into(), vec!["Ctrl+D".into()]);
    set.keys.insert("Tools ▸ Pen Tool".into(), vec!["Y".into()]);
    shortcuts::activate(Some(set));
    let d = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::D);
    let y = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Y);
    let p = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::P);
    let (got_d, got_y, got_p) = (press(&d), press(&y), press(&p));
    let shown = shortcuts::shown("Edit", "Copy");
    shortcuts::activate(None);
    assert_eq!(got_d, vec![Command::Copy]);
    assert_eq!(got_y, vec![Command::Tool(session::Tool::Pen)]);
    assert!(got_p.is_empty(), "{got_p:?}");
    assert_eq!(shown, Some(d));
    assert_eq!(press(&d), vec![Command::Duplicate]);
}

/// A font symbol's font this computer lacks is a missing one too.
#[test]
fn font_mapping_lists_font_symbols() {
    let mut doc = ide_model::Document::new_blank("a.fla");
    let item = ide_model::LibItem {
        kind: "DOMFontItem".into(),
        name: Some("F".into()),
        font: Some("NoSuchFace".into()),
        ..Default::default()
    };
    let mut fonts = ide_model::List::new("fonts");
    fonts.push(item);
    doc.dom.fonts = Some(fonts);
    let db = ide_render::fonts::FontDb::new();
    assert_eq!(crate::font_mapping::missing(&doc, &db), ["NoSuchFace"]);
}

/// Ctrl+= and Ctrl+- zoom the Stage, not the interface (egui's own use of them).
#[test]
fn zoom_keys_are_the_stages() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    assert!(!ctx.options(|o| o.zoom_with_keyboard));
}

/// Preferences ▸ Text ▸ Use ¥ key to insert \ character: a ¥ typed in a focused script
/// editor becomes a backslash; off, or another widget focused, it stays.
#[test]
fn yen_types_a_backslash() {
    let typed = |on: bool, focus: bool| {
        let ctx = egui::Context::default();
        let id = egui::Id::new("editor");
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Text("a¥b".into()));
        let mut out = String::new();
        let mut o = ctx.run_ui(input, |ui| {
            if focus {
                ui.memory_mut(|m| m.request_focus(id));
            }
            prefs::yen_to_backslash(ui, id, on);
            ui.input(|i| {
                for e in &i.events {
                    if let egui::Event::Text(t) = e {
                        out.push_str(t);
                    }
                }
            });
        });
        o.textures_delta.clear();
        out
    };
    assert_eq!(typed(true, true), "a\\b");
    assert_eq!(typed(false, true), "a¥b");
    assert_eq!(typed(true, false), "a¥b");
}

/// Preferences ▸ Text ▸ Default text orientation, as it was at launch: the Text tool starts
/// vertical, left to right.
#[test]
fn text_tool_starts_vertical() {
    assert_eq!(session::TextTool::launch(false).field.orientation, None);
    assert_eq!(
        session::TextTool::launch(true).field.orientation.as_deref(),
        Some("vertical left to right")
    );
}

/// Modify ▸ Document's Match ▸ Contents and Scale content with stage, as legacy 5.5 did them.
#[test]
fn document_match_contents_and_scale_content() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    let read = "var d = fl.getDocumentDOM(); var o = d.width + 'x' + d.height;\n\
             var l = d.getTimeline().layers[0];\n\
             for (var f = 0; f < l.frames.length; f++) { var fr = l.frames[f];\n\
               if (fr.startFrame != f) continue;\n\
               for (var i = 0; i < fr.elements.length; i++) { var e = fr.elements[i];\n\
                 o += ' ' + e.elementType + '@' + Math.round(e.left * 100) / 100 + ',' + Math.round(e.top * 100) / 100; } }\n\
             fl.trace(o);";
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewRectangle({left:100, top:50, right:200, bottom:150}, 0); d.selectNone();\n\
             d.library.addNewItem('movie clip', 'mc'); d.library.editItem('mc');\n\
             d.addNewRectangle({left:0, top:0, right:40, bottom:30}, 0); d.exitEditMode();\n\
             d.library.addItemToDocument({x: 320, y: 220}, 'mc');\n\
             d.getTimeline().insertBlankKeyframe(5);\n\
             d.addNewOval({left:400, top:300, right:450, bottom:340});",
    )
    .unwrap();
    let (x0, y0, x1, y1) = s.contents_bounds().unwrap();
    assert!(
        (x1 - x0 - 351.0).abs() < 0.6 && (y1 - y0 - 291.0).abs() < 0.6,
        "{x0} {y0} {x1} {y1}"
    );
    let mut d = ide_command::DocumentSettings::of(&s.doc.dom);
    (d.width, d.height) = (x1 - x0, y1 - y0);
    s.document_settings(d.clone(), true, None, true).unwrap();
    let out = s.run_jsfl(read).unwrap();
    assert!(out.contains("instance@200.5,155.5"), "{out}");
    assert!(out.contains("shape@0.5,0.5"), "{out}");
    assert!(out.contains("shape@300.5,250.5"), "{out}");
    // 351 × 291 → 702 × 582... Legacy 5.5's case: 702 × 291 → 1404 × 400.
    (d.width, d.height) = (702.0, 291.0);
    s.document_settings(d.clone(), false, None, true).unwrap();
    (d.width, d.height) = (1404.0, 400.0);
    s.document_settings(d, false, Some((true, true)), true)
        .unwrap();
    let out = s.run_jsfl(read).unwrap();
    assert!(out.starts_with("1404x400"), "{out}");
    assert!(out.contains("instance@275.6,213.75"), "{out}");
    assert!(out.contains("shape@413.05,344.35"), "{out}");
    // One step each.
    assert_eq!(s.history.done().last().unwrap().label, "Document Settings");
}

/// Preferences ▸ General ▸ Scale Content with both options off: the content's bounds (every
/// layer's) are scaled about their centre onto the new stage's centre, locked and hidden layers
/// left where they were.
#[test]
fn scale_content_centred_without_locked_and_hidden() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM(); d.width = 2200; d.height = 800;\n\
             var t = d.getTimeline();\n\
             d.addNewRectangle({left:200, top:100, right:400, bottom:300}, 0); d.selectNone();\n\
             t.addNewLayer('locked');\n\
             d.addNewRectangle({left:700, top:500, right:900, bottom:700}, 0); d.selectNone();\n\
             t.addNewLayer('hidden');\n\
             d.addNewRectangle({left:600, top:150, right:700, bottom:250}, 0); d.selectNone();\n\
             t.layers[t.findLayerIndex('locked')[0]].locked = true;\n\
             t.layers[t.findLayerIndex('hidden')[0]].visible = false;",
    )
    .unwrap();
    let read = "var t = fl.getDocumentDOM().getTimeline(); var o = '';\n\
             for (var l = 0; l < t.layers.length; l++) { var e = t.layers[l].frames[0].elements[0];\n\
               o += t.layers[l].name + '@' + Math.round(e.left * 100) / 100 + ',' +\n\
                 Math.round(e.top * 100) / 100 + ' ' + Math.round(e.width * 100) / 100 + ';'; }\n\
             fl.trace(o);";
    let before = s.run_jsfl(read).unwrap();
    let mut d = ide_command::DocumentSettings::of(&s.doc.dom);
    (d.width, d.height) = (1100.0, 400.0);
    s.document_settings(d, false, Some((false, false)), true)
        .unwrap();
    let out = s.run_jsfl(read).unwrap();
    // Legacy 5.5's: Layer 1's 200 × 200 at (200, 100) to 100 × 100 at (375, 50).
    assert!(out.contains("Layer 1@375,50 100;"), "{out}");
    let keep = |n: &str| {
        let f = |t: &str| t.split(';').find(|x| x.starts_with(n)).unwrap().to_owned();
        assert_eq!(f(&out), f(&before), "{n}");
    };
    keep("locked");
    keep("hidden");
}

/// The small menu items: Edit Symbols / Edit Document, View ▸ Go To, Pasteboard, Hide Edges, Show
/// Tab Order, Transform ▸ Scale / Rotate and Skew, Every main-menu item SplashCraft has no command
/// for is greyed (none says "not implemented yet"): with a document open and without.
#[test]
fn items_without_commands_are_greyed() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    for open in [false, true] {
        if open {
            app.run(&ctx, Command::New);
        }
        for (t, items) in MENUS {
            for i in items.iter() {
                // Separators and the lists the menus build (recent files, workspaces...).
                if i.ends_with('-') || i.ends_with('*') {
                    continue;
                }
                if App::menu_command(t, i).is_none() {
                    assert!(!app.menu_enabled(t, i), "{t} ▸ {i} (document: {open})");
                }
            }
        }
    }
}

/// No document: Edit's "Paste" and Window's "Controller" after Tools, as legacy 5.5 names them,
/// each its menu item's command.
#[test]
fn menu_names_without_document() {
    let items = |t: &str| MENUS.iter().find(|(m, _)| *m == t).unwrap().1;
    let edit = menu_without_document("Edit", items("Edit")).unwrap();
    assert!(
        edit.contains(&"Paste") && !edit.contains(&"Paste in Center"),
        "{edit:?}"
    );
    let window = menu_without_document("Window", items("Window")).unwrap();
    let tools = window.iter().position(|i| *i == "Tools").unwrap();
    assert_eq!(window[tools + 1], "Controller", "{window:?}");
    assert!(!window.iter().any(|i| i.starts_with("Toolbars")));
    assert_eq!(
        App::menu_command("Window", "Controller"),
        Some(Command::ToggleController)
    );
    assert_eq!(
        App::menu_command("Edit", "Paste"),
        Some(Command::Paste(true))
    );
    let app = App::headless();
    assert!(app.menu_enabled("Window", "Controller"));
    assert!(!app.menu_enabled("Edit", "Paste"));
}

/// Items for formats outside SplashCraft (docs/gap-analysis.md §9) are greyed: Export
/// Selection (FXG) and Publish Preview ▸ Projector, which Default skips too.
#[test]
fn deferred_formats_are_greyed() {
    use ide_command::publish_settings as ps;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    assert!(!app.menu_enabled("File", "Export ▸ Export Selection…"));
    let mut doc = ide_model::Document::default();
    let mut x = ps::new_document("a");
    for key in ["flash", "html", "gif", "jpeg", "png"] {
        ps::set(&mut x, ps::FORMAT_GROUP, key, "0");
    }
    ps::set(&mut x, ps::FORMAT_GROUP, "projectorWin", "1");
    doc.publish_settings = Some(x);
    let ticked = Preview::ticked(&doc);
    assert!(ticked.iter().all(|t| !t.2), "{ticked:?}");
    assert_eq!(Preview::default_of(&ticked), None);
    assert!(export_ui::IMAGE_FORMATS.iter().all(|f| f.1 != "fxg"));
    assert!(export_ui::MOVIE_FORMATS.iter().all(|f| f.1 != "mov"));
}

/// Duplicate Window, Delete Envelope greyed, Advanced Smooth through its dialog's op.
#[test]
fn small_menu_items() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.library.addNewItem('movie clip', 'Clip'); d.library.editItem('Clip');\n\
             d.addNewRectangle({left: 0, top: 0, right: 80, bottom: 50}, 0); d.exitEditMode();\n\
             d.library.addItemToDocument({x: 140, y: 100}, 'Clip');\n\
             d.getTimeline().layers[0].frames[0].elements[0].tabIndex = 3;\n\
             d.addNewScene('Two');",
    )
    .unwrap();
    // Go To: First / Next / Last / a scene by name.
    app.run(&ctx, Command::GoTo(GoTo::First));
    assert_eq!(app.session.as_ref().unwrap().current_scene(), 0);
    assert!(app.menu_enabled("View", "Go to ▸ Next"));
    assert!(!app.menu_enabled("View", "Go to ▸ Previous"));
    app.run(&ctx, Command::GoTo(GoTo::Last));
    assert_eq!(app.session.as_ref().unwrap().current_scene(), 1);
    app.run(&ctx, Command::GoTo(GoTo::Scene(0)));
    assert_eq!(app.session.as_ref().unwrap().current_scene(), 0);
    // Edit Symbols on the selected instance, Edit Document back.
    let er = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    app.session.as_mut().unwrap().selection = vec![er];
    app.run(&ctx, Command::EditSymbols);
    let s = app.session.as_ref().unwrap();
    assert_eq!(
        s.current().timeline,
        ide_model::TimelineRef::Symbol("Clip".into())
    );
    assert_eq!(
        s.selection.len() + s.parts.len(),
        1,
        "its contents selected"
    );
    app.run(&ctx, Command::EditSymbols);
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.path.len(), 1);
    assert_eq!(s.tab_indexes(), vec![(er, 3)]);
    // Toggles and their ticks.
    for (c, item) in [
        (Command::TogglePasteboard, "Pasteboard"),
        (Command::ToggleHideEdges, "Hide Edges"),
        (Command::ToggleTabOrder, "Show Tab Order"),
    ] {
        let before = app.menu_checked("View", item);
        app.run(&ctx, c);
        assert_ne!(app.menu_checked("View", item), before, "{item}");
    }
    let s = app.session.as_ref().unwrap();
    assert!(!s.pasteboard && s.hide_edges && s.show_tab_order);
    // Transform ▸ Scale / Rotate and Skew: Free Transform with that modifier alone.
    app.run(
        &ctx,
        App::menu_command("Modify", "Transform ▸ Rotate and Skew").unwrap(),
    );
    let s = app.session.as_ref().unwrap();
    assert!(s.tool == session::Tool::FreeTransform && s.ft_rotate && !s.ft_scale);
    assert!(app.menu_checked("Modify", "Transform ▸ Rotate and Skew"));
    app.run(
        &ctx,
        App::menu_command("Modify", "Transform ▸ Scale").unwrap(),
    );
    let s = app.session.as_ref().unwrap();
    assert!(s.ft_scale && !s.ft_rotate && !s.distort && !s.envelope);
    assert!(!app.menu_enabled("Modify", "Combine Objects ▸ Delete Envelope"));
    // Duplicate Window: a second tab on the same document, where it was.
    let base = {
        let s = app.session.as_ref().unwrap();
        s.stem().to_owned()
    };
    app.run(&ctx, Command::DuplicateWindow);
    assert_eq!(app.doc_count(), 2);
    let w = app.session.as_ref().unwrap();
    assert_eq!(doc_label(w).trim_end_matches('*'), format!("{base}:2"));
    assert_eq!(w.current().timeline, ide_model::TimelineRef::Scene(0));
    // Advanced Smooth on a zigzag: the sharp corners rounded (curves appear).
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
            "var d = fl.getDocumentDOM(); d.selectNone();\n\
             d.addNewLine({x: 60, y: 300}, {x: 110, y: 200}); d.addNewLine({x: 110, y: 200}, {x: 160, y: 300});\n\
             d.selectNone();",
        )
        .unwrap();
    s.select_all();
    let shapes: Vec<_> = s
        .selection
        .iter()
        .copied()
        .filter(|er| {
            matches!(
                ide_command::element(&s.doc, &s.path(*er)),
                Some(ide_model::PageElement::Shape(_))
            )
        })
        .collect();
    s.selection = shapes;
    assert!(app.menu_enabled("Modify", "Shape ▸ Advanced Smooth…"));
    let s = app.session.as_mut().unwrap();
    s.modify_shape(ide_command::ShapeOp::AdvancedSmooth {
        below: Some(90.0),
        above: None,
        strength: 50.0,
    })
    .unwrap();
    assert!(
        s.history
            .done()
            .last()
            .is_some_and(|h| h.label == "Advanced Smooth")
    );
}

/// The Movie Explorer's Edit in Place on a definition row (at the symbol's first instance in the
/// scene, its contents selected) and Rename on a scene row.
#[test]
fn explorer_edit_in_place_and_scene_rename() {
    use movie_explorer::ExplorerAct as E;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.library.addNewItem('graphic', 'Gfx'); d.library.editItem('Gfx');\n\
             d.addNewRectangle({left: 0, top: 0, right: 40, bottom: 40}, 0); d.exitEditMode();\n\
             d.addNewRectangle({left: 200, top: 200, right: 240, bottom: 240}, 0);\n\
             d.library.addItemToDocument({x: 100, y: 100}, 'Gfx'); d.selectNone();",
    )
    .unwrap();
    let s = app.session.as_ref().unwrap();
    let t = movie_explorer::first_instance(&s.doc, 0, "Gfx").expect("an instance");
    assert!(movie_explorer::first_instance(&s.doc, 0, "None").is_none());
    app.run(
        &ctx,
        Command::Panel(panels::Act::Explore(E::EditInPlace(t))),
    );
    let s = app.session.as_ref().unwrap();
    assert_eq!(
        s.current().timeline,
        ide_model::TimelineRef::Symbol("Gfx".into())
    );
    assert_eq!(s.path.len(), 2, "in place: the scene stays in the edit bar");
    assert_eq!(s.selection.len() + s.parts.len(), 1);
    app.run(
        &ctx,
        Command::Panel(panels::Act::Explore(E::RenameScene(0, "Intro".into()))),
    );
    assert_eq!(app.session.as_ref().unwrap().scene_names()[0], "Intro");
}

/// The Movie Explorer's Edit in New Window, on a symbol definition row (nothing selected): the
/// symbol in `name:2`, its contents selected.
#[test]
fn explorer_edit_in_new_window() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.library.addNewItem('graphic', 'Gfx'); d.library.editItem('Gfx');\n\
             d.addNewRectangle({left: 0, top: 0, right: 40, bottom: 40}, 0); d.exitEditMode();",
    )
    .unwrap();
    s.selection.clear();
    s.dirty = false;
    let base = s.stem().to_owned();
    app.run(&ctx, Command::EditInNewWindow(Some("Gfx".into())));
    assert_eq!(app.doc_count(), 2);
    let w = app.session.as_ref().unwrap();
    assert_eq!(doc_label(w), format!("{base}:2"));
    assert_eq!(
        w.current().timeline,
        ide_model::TimelineRef::Symbol("Gfx".into())
    );
    assert_eq!(w.selection.len() + w.parts.len(), 1);
}

#[test]
fn edit_in_new_window_shares_the_document() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.library.addNewItem('movie clip', 'Clip'); d.library.editItem('Clip');\n\
             d.addNewRectangle({left: 0, top: 0, right: 80, bottom: 50}, 0); d.exitEditMode();\n\
             d.library.addItemToDocument({x: 140, y: 100}, 'Clip');",
    )
    .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    s.dirty = false;
    let base = s.stem().to_owned();
    let (cmd, _) = app.stage_act(stage_menu::Act::EditInNewWindow);
    app.run(&ctx, cmd.expect("on for a symbol instance"));
    assert_eq!(app.doc_count(), 2);
    assert_eq!(app.active_at, 1);
    let w = app.session.as_ref().unwrap();
    assert_eq!(doc_label(w), format!("{base}:2"));
    assert_eq!(
        w.current().timeline,
        ide_model::TimelineRef::Symbol("Clip".into())
    );
    assert_eq!(w.path.len(), 1);
    assert!(app.others[0].stale && !w.stale);
    // An edit in the new window.
    let steps = w.history.done().len();
    let clip_of = |s: &Session| {
        s.doc
            .symbols
            .iter()
            .find(|(_, x)| x.item.name.as_deref() == Some("Clip"))
            .map(|(_, x)| format!("{:?}", x.item))
            .unwrap()
    };
    let before = clip_of(w);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl("fl.getDocumentDOM().addNewOval({left: 10, top: 60, right: 40, bottom: 90});")
        .unwrap();
    assert!(s.dirty);
    // Both tabs marked changed.
    assert_eq!(app.tab_label(&app.others[0]), format!("{base}*"));
    let s = app.session.as_ref().unwrap();
    let after = s.history.done().len();
    assert!(after > steps);
    let clip = |s: &Session| {
        s.doc
            .symbols
            .iter()
            .find(|(_, x)| x.item.name.as_deref() == Some("Clip"))
            .map(|(_, x)| format!("{:?}", x.item))
            .unwrap()
    };
    let edited = clip(s);
    let s = app.session.as_mut().unwrap();
    assert_eq!(
        s.run_jsfl(
            "var t = fl.getDocumentDOM().getTimeline(); \
                 fl.trace(t.name + ' ' + t.layers[0].frames[0].elements.length);"
        )
        .unwrap(),
        "Clip 1\n"
    );
    assert_ne!(edited, before, "the oval went into Clip");

    // Back in the first window: the same document, History and changed mark.
    app.run(&ctx, Command::SwitchDocument(0));
    let s = app.session.as_ref().unwrap();
    assert!(!s.stale && app.others[0].stale);
    assert_eq!(clip(s), edited);
    assert_eq!(s.history.done().len(), after);
    assert!(s.dirty);
    assert_eq!(doc_label(s), format!("{base}*"));
    assert!(matches!(
        s.current().timeline,
        ide_model::TimelineRef::Scene(0)
    ));
    // Closing the second window asks nothing; the first keeps the changes.
    app.run(&ctx, Command::CloseDocument(1));
    assert!(app.save_prompt.is_none());
    assert_eq!(app.doc_count(), 1);
    let s = app.session.as_ref().unwrap();
    assert_eq!(doc_label(s), format!("{base}*"));
    assert!(s.dirty && !s.stale);
    assert_eq!(clip(s), edited);
}

/// While a script runs: what was typed before is in its document, keys do nothing but Quit,
/// the panels get no input, and what changes the document meanwhile all the same isn't lost.
#[test]
fn nothing_is_lost_while_a_script_runs() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.run_script(
        "x",
        "fl.getDocumentDOM().getTimeline().addNewLayer('Made');",
    );
    assert!(app.script_running());
    let key = |key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let frame = |app: &mut App, events: Vec<egui::Event>| {
        let mut raw = egui::RawInput {
            events,
            ..Default::default()
        };
        app.hold_input(&mut raw);
        let mut seen = (0, 0);
        let mut out = ctx.run_ui(raw, |ui| {
            seen.0 = ui.input(|i| i.events.len());
            modal::suspend(ui.ctx(), app.script_running());
            seen.1 = ui.input(|i| i.events.len());
            modal::resume(ui.ctx());
        });
        out.textures_delta.clear();
        seen
    };
    // A script's own dialog can get the input, the panels can't.
    assert_eq!(frame(&mut app, vec![key(egui::Key::F6)]), (1, 0));
    // SWF HISTORY, as a publish ending now writes it.
    app.record_swf(None, 1234);
    for _ in 0..2000 {
        app.job_frame(&ctx);
        if app.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!app.script_running());
    let s = app.session.as_mut().unwrap();
    assert_eq!(ide_command::swf_history::entries(&s.doc).len(), 1);
    assert_eq!(
        s.timeline()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .count(),
        2
    );
    s.undo();
    assert_eq!(
        s.timeline()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .count(),
        1
    );
    // Listeners: the input waits for them, in its order.
    app.run_script("y", "");
    app.job.as_mut().unwrap().event = true;
    assert_eq!(
        frame(&mut app, vec![key(egui::Key::A), key(egui::Key::B)]),
        (0, 0)
    );
    app.job = None;
    assert_eq!(frame(&mut app, vec![key(egui::Key::C)]), (3, 3));
}

/// What changes without a step while a text is edited stays when the edit becomes one.
#[test]
fn a_text_edit_keeps_what_changed_meanwhile() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.run_jsfl("fl.getDocumentDOM().addNewText({left: 10, top: 10, right: 90, bottom: 40}, 'Hi');")
        .unwrap();
    let path = s.path(ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    });
    s.text_begin(path.clone(), 0);
    s.text_type("Oh ");
    s.add_swf_history(99, 1);
    s.text_end();
    let Some(ide_model::PageElement::Text(t)) = ide_command::element(&s.doc, &path) else {
        panic!()
    };
    let text: String = ide_command::text::chars(t).iter().map(|c| c.0).collect();
    assert_eq!(text, "Oh Hi");
    assert_eq!(ide_command::swf_history::entries(&s.doc).len(), 1);
    s.undo();
    assert_eq!(ide_command::swf_history::entries(&s.doc).len(), 1);
}

/// A file another program changed isn't saved over without a question, by hand or by
/// Auto-Save; one that is gone is written again.
#[test]
fn a_file_changed_outside_asks_before_save() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let dir = std::env::temp_dir().join(format!("splashcraft-outside-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    fn touch(app: &mut App) {
        let s = app.session.as_mut().unwrap();
        let c = ide_command::DocumentSettings {
            frame_rate: s.doc.dom.frame_rate() + 1.0,
            auto_save: true,
            auto_save_minutes: 1,
            ..ide_command::DocumentSettings::of(&s.doc.dom)
        };
        s.edit("Document Settings", ide_command::Command::SetDocument(c))
            .unwrap();
    }
    app.run(&ctx, Command::New);
    // An FLA, and an uncompressed document of which one file is.
    for (t, path, other) in [
        (100.0, "a.fla", "a.fla"),
        (1000.0, "u/u.xfl", "u/PublishSettings.xml"),
    ] {
        let (path, other) = (dir.join(path), dir.join(other));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        app.save_to(&path, true);
        let path = app.session.as_ref().unwrap().file.clone().unwrap();
        touch(&mut app);
        app.run(&ctx, Command::Save);
        assert!(app.warn_ask.is_none() && !app.session.as_ref().unwrap().dirty);
        touch(&mut app);
        std::fs::write(&other, b"theirs").unwrap();
        let theirs = || std::fs::read(&other).unwrap() == b"theirs";
        app.auto_save(&ctx, t);
        app.auto_save(&ctx, t + 100.0);
        assert!(app.status.starts_with("Not auto-saved"), "{}", app.status);
        assert!(theirs());
        app.run(&ctx, Command::Save);
        let ask = app.warn_ask.take().expect("asks");
        assert!(ask.pending.text.contains("Another program"));
        app.warn_go(&ctx, ask.pending.then.clone(), false);
        assert!(theirs() && app.session.as_ref().unwrap().dirty);
        app.warn_go(&ctx, ask.pending.then, true);
        assert!(!theirs() && !app.session.as_ref().unwrap().dirty);
        touch(&mut app);
        app.run(&ctx, Command::Save);
        assert!(app.warn_ask.is_none());
        if path.ends_with("a.fla") {
            touch(&mut app);
            std::fs::remove_file(&path).unwrap();
            app.run(&ctx, Command::Save);
            assert!(app.warn_ask.is_none() && path.is_file());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Strings files that are damaged aren't replaced, and the document stays changed; a
/// failed Save As leaves the document with its file.
#[test]
fn a_save_that_fails_in_part_says_so() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let dir = std::env::temp_dir().join(format!("splashcraft-part-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    app.run(&ctx, Command::New);
    let path = dir.join("s.fla");
    let s = app.session.as_mut().unwrap();
    let set = ide_command::strings::Settings {
        languages: vec!["en (English)".into()],
        ..Default::default()
    };
    s.edit("Strings Settings", ide_command::strings::set_settings(&set))
        .unwrap();
    s.strings.set("IDS_A", "en", "One");
    assert!(app.save_to(&path, true));
    assert!(!app.session.as_ref().unwrap().dirty);
    let file = Session::strings_file(&path, "en");
    assert!(file.is_file());
    std::fs::write(&file, b"<xliff><broken").unwrap();
    app.save_to(&path, false);
    assert_eq!(std::fs::read(&file).unwrap(), b"<xliff><broken");
    assert!(app.session.as_ref().unwrap().dirty && app.class_alert.is_some());
    let before = app.session.as_ref().unwrap().doc.save().files;
    assert!(!app.save_to(&dir.join("none/there/t.fla"), true));
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.file.as_deref(), Some(&*path));
    assert!(s.doc.save().files == before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two windows of one document: whichever is active, saving, Auto-Recovery, Revert, quitting
/// and scripts work on the one document, never on what a window remembers of it.
#[test]
fn two_windows_never_lose_the_document() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let dir = std::env::temp_dir().join(format!("splashcraft-windows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("w.fla");
    fn cur(app: &mut App) -> &mut Session {
        app.session.as_mut().unwrap()
    }
    fn rate(app: &mut App, r: f64) {
        let s = cur(app);
        let set = ide_command::DocumentSettings {
            frame_rate: r,
            ..ide_command::DocumentSettings::of(&s.doc.dom)
        };
        s.edit("Document Settings", ide_command::Command::SetDocument(set))
            .unwrap();
    }
    app.run(&ctx, Command::New);
    app.save_to(&path, true);
    cur(&mut app).strings.set("IDS_A", "en", "One");
    rate(&mut app, 10.0);
    app.duplicate_window();
    assert_eq!(app.doc_count(), 2);
    // The strings came along; more are typed here and seen in the first window.
    assert_eq!(cur(&mut app).strings.get("IDS_A", "en"), Some("One"));
    cur(&mut app).strings.set("IDS_B", "en", "Two");
    rate(&mut app, 11.0);
    // The first window's old copy, changed as well, isn't what Auto-Recovery writes.
    app.write_recovery_copies();
    let copy = dir.join("RECOVER_w.fla");
    let got = session::load_path(&copy).unwrap();
    assert_eq!(got.dom.frame_rate, Some(11.0));
    // Saved here: the other's old mark asks nothing at Quit, and isn't auto-saved.
    app.save_to(&path, false);
    assert!(app.others[0].stale && app.others[0].dirty);
    app.request_quit(&ctx);
    assert!(app.quit_ok && app.save_prompt.is_none() && app.closing_all.is_none());
    app.quit_ok = false;
    app.run(&ctx, Command::SwitchDocument(0));
    assert_eq!(cur(&mut app).strings.get("IDS_B", "en"), Some("Two"));
    // A script's changes reach the document though another window was activated since.
    let (input, ids) = app.jsfl_input();
    assert_eq!(input.documents.len(), 1);
    let out = ide_jsfl::run_at(
        "fl.getDocumentDOM().frameRate = 12;",
        ide_jsfl::default_host(),
        input.fonts,
        input.documents,
        input.toolbar,
        input.start,
    );
    app.run(&ctx, Command::SwitchDocument(1));
    app.apply_script(out, &ids).unwrap();
    assert_eq!(cur(&mut app).doc.dom.frame_rate, Some(12.0));
    // Revert: both windows show the file's contents, still one document.
    app.revert();
    assert_eq!(cur(&mut app).doc.dom.frame_rate, Some(11.0));
    app.run(&ctx, Command::SwitchDocument(0));
    let s = cur(&mut app);
    assert!(!s.stale && !s.dirty);
    assert_eq!(s.doc.dom.frame_rate, Some(11.0));
    assert_eq!(doc_label(s), "w.fla");
    // Closing one keeps the recovery copy; a script closing the document closes both.
    rate(&mut app, 13.0);
    app.write_recovery_copies();
    app.duplicate_window();
    app.run(&ctx, Command::Close);
    app.auto_recovery(0.0);
    assert!(copy.exists());
    app.save_to(&path, false);
    assert_eq!(app.doc_count(), 2);
    app.run_script_now("x", "fl.getDocumentDOM().close(false);");
    assert_eq!(app.doc_count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Modify ▸ Bitmap ▸ Trace Bitmap…: on only with a bitmap selected; opens its dialog on
/// the defaults; OK traces it into a selected floating shape as one History step.
/// Edit ▸ Edit Selected on a text field edits it with the Text tool, the caret at its end; text
/// copied from a field is pasted into another with its formatting (legacy 5.5).
#[test]
fn text_edit_selected_and_formatted_paste() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.tool = session::Tool::Text;
    // "xyz" first (the size below also becomes the tool's).
    s.text_new((100.0, 200.0), None).unwrap();
    s.text_type("xyz");
    s.text_end();
    s.text_new((100.0, 100.0), None).unwrap();
    s.text_type("AB");
    s.text_caret(0, false);
    s.text_caret(1, true);
    s.text_attrs(&|a| a.size = Some(30.0));
    s.text_end();
    s.tool = session::Tool::Selection;
    let er = |k| ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: k,
    };
    s.selection = vec![er(1)];
    assert!(app.menu_enabled("Edit", "Edit Selected"));
    app.run(&ctx, Command::EditSelected);
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.tool, session::Tool::Text);
    assert_eq!(s.text_range(), Some((2, 2)));
    // Copy all of "AB", paste at the end of "xyz".
    s.text_caret(0, true);
    text_clip_set(&ctx, s);
    s.text_end();
    s.selection = vec![er(0)];
    app.run(&ctx, Command::EditSelected);
    let s = app.session.as_mut().unwrap();
    text_paste(&ctx, s, "AB");
    let sizes: Vec<(char, Option<f64>)> = ide_command::text::chars(s.edited_text().unwrap())
        .into_iter()
        .map(|(c, a)| (c, a.size))
        .collect();
    let plain = sizes[0].1;
    assert_eq!(
        sizes,
        [
            ('x', plain),
            ('y', plain),
            ('z', plain),
            ('A', Some(30.0)),
            ('B', plain)
        ]
    );
    // Text from elsewhere is pasted plain.
    text_paste(&ctx, s, "q");
    assert_eq!(
        ide_command::text::chars(s.edited_text().unwrap())[5].1.size,
        plain
    );
}

/// Optimize Curves' Preview: strength 0 and Preview at each opening, no step at 0; a strength
/// previews as an "Optimize Curves" step, another strength redoes it, unticking or Cancel undoes it
/// (left to redo); OK keeps a preview with its totals from before it.
#[test]
fn optimize_curves_preview() {
    use ide_command::ShapeOp;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let mut s = session::Session::new("t".into(), ide_model::Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewOval({left: 100, top: 100, right: 250, bottom: 220}, false, false);\n\
             d.addNewOval({left: 200, top: 150, right: 330, bottom: 280}, false, false);\n\
             d.selectAll();",
    )
    .unwrap();
    s.selection = s.renderer.selectable(&s.current().timeline.clone(), 0);
    app.session = Some(s);
    app.last_optimize = ShapeOp::Optimize {
        strength: 70.0,
        multiple: true,
    };
    app.run(&ctx, Command::OptimizeDialog);
    let at = |v: f64| ShapeOp::Optimize {
        strength: v,
        multiple: true,
    };
    assert_eq!(app.shape_dialog, Some(at(0.0)));
    assert!(app.optimize_preview_on);
    let steps = app.session.as_ref().unwrap().history.done().len();
    let doc0 = app.session.as_ref().unwrap().doc.clone();
    app.optimize_preview(at(0.0));
    assert_eq!(app.session.as_ref().unwrap().history.done().len(), steps);
    app.optimize_preview(at(100.0));
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.history.done().len(), steps + 1);
    assert_eq!(s.history.done().last().unwrap().label, "Optimize Curves");
    let totals = app.optimize_preview.as_ref().unwrap().totals;
    app.optimize_preview(at(50.0));
    assert_eq!(
        app.session.as_ref().unwrap().history.done().len(),
        steps + 1
    );
    // Unticked: undone, left to redo.
    app.optimize_preview_on = false;
    app.optimize_preview(at(50.0));
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.history.done().len(), steps);
    assert!(!s.history.undone().is_empty());
    assert_eq!(format!("{:?}", s.doc.dom), format!("{:?}", doc0.dom));
    // Ticked again at 100, then OK: one step, the totals from before.
    app.optimize_preview_on = true;
    app.optimize_preview(at(100.0));
    app.optimize_ok(at(100.0));
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.history.done().len(), steps + 1);
    let (before, _) = totals;
    assert!(
        s.notice
            .as_deref()
            .is_some_and(|n| n.contains(&format!("had {before} curves")))
    );
    assert!(app.optimize_preview.is_none() && app.shape_dialog.is_none());
}

/// Once History holds as many steps as Preferences ▸ Undo levels allow, its length stays
/// the same: previews are still taken back and an action of several steps is still one.
#[test]
fn a_full_history_undoes_as_a_short_one() {
    use ide_command::ShapeOp;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let mut s = session::Session::new("t".into(), ide_model::Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewOval({left: 100, top: 100, right: 250, bottom: 220}, false, false);\n\
             d.addNewOval({left: 200, top: 150, right: 330, bottom: 280}, false, false);\n\
             d.selectAll();\n\
             for (var i = 0; i < 120; i++) d.moveSelectionBy({x: 1, y: 0});",
    )
    .unwrap();
    let levels = prefs::behavior().undo_levels as usize;
    s.end_frame(None);
    assert_eq!(s.history.done().len(), levels);
    s.selection = s.renderer.selectable(&s.current().timeline.clone(), 0);
    app.session = Some(s);
    let dom = |app: &App| format!("{:?}", app.session.as_ref().unwrap().doc.dom);
    let frame = |app: &mut App| app.session.as_mut().unwrap().end_frame(None);
    let before = dom(&app);
    let at = app.session.as_ref().unwrap().history.position();
    let op = ShapeOp::Optimize {
        strength: 100.0,
        multiple: true,
    };
    app.optimize_preview_on = true;
    // The dialog asks in every frame.
    for _ in 0..5 {
        app.optimize_preview(op);
        frame(&mut app);
    }
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.history.position(), at + 1, "one step, not one a frame");
    assert_eq!(s.history.done().len(), levels);
    assert!(dom(&app) != before, "optimized");
    app.optimize_unpreview();
    assert!(dom(&app) == before, "Cancel");
    // Edit ▸ Repeat.
    app.run(&ctx, Command::Nudge(1.0, 0.0));
    frame(&mut app);
    app.run(&ctx, Command::Nudge(1.0, 0.0));
    frame(&mut app);
    assert!(app.repeat_label().is_some());
    // Steps made one, more than there is room for.
    let s = app.session.as_mut().unwrap();
    let (doc, from) = (format!("{:?}", s.doc.dom), s.history.position());
    s.selection = s.renderer.selectable(&s.current().timeline.clone(), 0);
    for _ in 0..levels + 20 {
        s.move_selection(1.0, 0.0);
    }
    let n = s.history.position() - from;
    assert_eq!(n, levels + 20);
    s.history.merge_last(n, "Many");
    s.end_frame(None);
    s.undo();
    assert!(format!("{:?}", s.doc.dom) == doc, "all undone at once");
}

/// Modify ▸ Convert to Bitmap from the menu: greyed with nothing selected; on a selected
/// instance, a bitmap instance in its place, selected, and "Bitmap 1" in the library.
#[test]
fn convert_to_bitmap_from_the_menu() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    assert!(!app.menu_enabled("Modify", "Convert to Bitmap"));
    let s = app.session.as_mut().unwrap();
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.library.addNewItem('movie clip', 'Box'); d.library.editItem('Box');\n\
             d.addNewRectangle({left: 0, top: 0, right: 40, bottom: 20}, 0); d.exitEditMode();\n\
             d.library.addItemToDocument({x: 100, y: 100}, 'Box');\n\
             d.selectAll();",
    )
    .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    assert!(app.menu_enabled("Modify", "Convert to Bitmap"));
    let c = App::menu_command("Modify", "Convert to Bitmap").unwrap();
    app.run(&ctx, c);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Convert to Bitmap");
    let f = ide_command::frame_elements(&s.doc, &s.frame_of(s.selection[0])).unwrap();
    let els: Vec<_> = f.iter().collect();
    assert_eq!(els.len(), 1);
    assert!(matches!(els[0], ide_model::PageElement::BitmapInstance(_)));
    assert!(
        s.doc
            .dom
            .media
            .iter()
            .flat_map(|m| m.iter())
            .any(|m| m.name.as_deref() == Some("Bitmap 1"))
    );
}

/// A JSFL script's calls become History steps, one per call that edits the document,
/// named after the method and carrying the call's JSFL; Undo takes them back one by one
/// to the original file, and the steps' JSFL replays to the same document. Its output
/// comes back.
#[test]
fn script_calls_are_steps() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    let original = s.fla_bytes();
    let out = s
        .run_jsfl(
            "var d = fl.getDocumentDOM();\n\
                 d.setCustomFill({color: '#336699'});\n\
                 d.addNewRectangle({left: 0, top: 0, right: 50, bottom: 50}, 0);\n\
                 for (var i = 0; i < 2; i++) d.getTimeline().insertFrames(2, true, 0);\n\
                 d.selectAll();\n\
                 d.moveSelectionBy({x: 10, y: 5});\n\
                 fl.trace(d.getTimeline().frameCount);",
        )
        .unwrap();
    assert_eq!(out, "5\n");
    let labels: Vec<&str> = s.history.done().iter().map(|h| h.label.as_str()).collect();
    assert_eq!(
        labels,
        ["Rectangle", "Insert Frame", "Insert Frame", "Move"]
    );
    let jsfl: Vec<&str> = s
        .history
        .done()
        .iter()
        .map(|h| h.jsfl.as_deref().unwrap())
        .collect();
    assert_eq!(
        jsfl[0],
        "fl.getDocumentDOM().setCustomFill({color: \"#336699\"});\n\
             fl.objectDrawingMode = false; \
             fl.getDocumentDOM().addNewRectangle({left: 0, top: 0, right: 50, bottom: 50}, 0);\n"
    );
    assert_eq!(
        jsfl[1],
        "fl.getDocumentDOM().getTimeline().insertFrames(2, true, 0);\n"
    );
    assert_eq!(
        jsfl[3],
        "fl.getDocumentDOM().selectAll();\n\
             fl.getDocumentDOM().moveSelectionBy({x: 10, y: 5});\n"
    );
    assert_eq!(s.frame_count(), 5);
    let done = s.fla_bytes();
    // The steps' JSFL makes the same document from the original.
    let (script, missing) = jsfl::script(s.history.done());
    assert_eq!(missing, 0);
    for _ in 0..4 {
        s.undo().unwrap();
    }
    assert_eq!(s.frame_count(), 1);
    assert_eq!(s.fla_bytes(), original);
    let mut replay = session::Session::new(s.name.clone(), (*s.doc).clone(), None);
    replay.run_jsfl(&script).unwrap();
    assert_eq!(replay.fla_bytes(), done);
    for _ in 0..4 {
        s.redo().unwrap();
    }
    assert_eq!(s.fla_bytes(), done);
    // An error after an edit: the edit stays, as its own step, and the error comes back.
    let r = s.run_jsfl("fl.getDocumentDOM().getTimeline().insertFrames(2, true, 0); nope();");
    assert!(r.is_err());
    assert_eq!(s.frame_count(), 7);
    assert_eq!(s.history.done().len(), 5);
    // A script that changes nothing adds no step.
    s.run_jsfl("fl.getDocumentDOM().selectAll();").unwrap();
    assert_eq!(s.history.done().len(), 5);
}

/// History ▸ Save As Command: the steps' JSFL, replayed on the document as it was,
/// makes the same document.
#[test]
fn recorded_steps_replay() {
    use session::{FrameAction, FrameSel, LayerAction};
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    // A drawing (not recordable yet) to work on, then recordable steps.
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    let start = (*s.doc).clone();
    let skip = s.history.done().len();
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::InsertFrame).unwrap();
    s.select_frames((0, 0), (5, 6));
    s.frame_action(FrameAction::InsertKeyframe).unwrap();
    s.layer_action(session::LayerAction::New(ide_command::layers::Kind::Normal))
        .unwrap();
    s.layer_action(LayerAction::Set(
        0,
        ide_command::layers::Prop::Name("Top".into()),
    ))
    .unwrap();
    s.frame_sel = Some(FrameSel {
        layers: (1, 1),
        frames: (2, 4),
    });
    s.frame_action(FrameAction::ClassicTween).unwrap();
    let steps = &s.history.done()[skip..];
    let (script, missing) = jsfl::script(steps);
    assert_eq!(missing, 0, "{script}");
    let out = ide_jsfl::run_with_documents(
        &script,
        Box::new(ide_jsfl::NoFiles),
        None,
        vec![("t".into(), start)],
    );
    assert_eq!(out.error, None, "{script}");
    let replayed = &out.documents[0].1;
    let layers = |d: &ide_model::Document| {
        let tl = d.timeline(&ide_model::TimelineRef::Scene(0)).unwrap();
        tl.layers
            .iter()
            .flat_map(|l| l.iter())
            .map(|l| {
                let mut l = l.clone();
                // Which layer is current/selected is UI state.
                l.current = None;
                l.is_selected = None;
                ide_model::XmlNode::to_xml(&l)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(layers(replayed), layers(&s.doc), "{script}");
}

/// History's selected steps stay the same ones when the oldest go (Undo levels), and
/// another document has none selected.
#[test]
fn step_selection_follows_its_steps() {
    let new = || session::Session::new("t".into(), ide_model::Document::new_blank("t"), None);
    let mut s = new();
    s.run_jsfl(
        "for (var i = 0; i < 5; i++) fl.getDocumentDOM().getTimeline().addNewLayer('l' + i);",
    )
    .unwrap();
    let mut sel = StepSelection::default();
    sel.follow(&s);
    sel.click(0, false, false);
    sel.click(3, true, false);
    let js = |sel: &StepSelection, s: &session::Session| {
        let v = sel.pick(s.history.done());
        v.into_iter().map(|s| s.jsfl.unwrap()).collect::<Vec<_>>()
    };
    let before = js(&sel, &s);
    assert_eq!(before.len(), 2);
    s.history.keep_last(3);
    sel.follow(&s);
    assert_eq!(js(&sel, &s), before[1..]);
    sel.follow(&new());
    assert!(sel.steps.is_empty());
}

/// Save As Command asks before it replaces a command, and says what is wrong with a name.
#[test]
fn save_as_command_asks_before_replacing() {
    let dir = std::env::temp_dir().join(format!("splashcraft-save-command-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Mine.jsfl"), "1;").unwrap();
    let mut d = SaveCommand::default();
    assert!(!d.ok(&dir) && d.error.is_some() && !d.replace);
    d.name = "Other".into();
    assert!(d.ok(&dir) && d.error.is_none());
    d.name = " Mine ".into();
    assert!(!d.ok(&dir) && d.replace);
    assert!(d.ok(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

/// History step selection: a click takes one step, Ctrl toggles, Shift takes a range from
/// the anchor; undone steps drop out.
#[test]
fn step_selection() {
    let step = |l: &str| ide_command::Step {
        label: l.into(),
        command: ide_command::Command::Batch(vec![]),
        inverse: ide_command::Command::Batch(vec![]),
        jsfl: Some(format!("{l}();")),
        before: None,
        after: None,
    };
    let done: Vec<_> = ["a", "b", "c", "d"].iter().map(|l| step(l)).collect();
    let labels = |v: Vec<ide_command::Step>| v.into_iter().map(|s| s.label).collect::<Vec<_>>();
    let mut sel = StepSelection::default();
    assert!(sel.pick(&done).is_empty());
    sel.click(0, false, false);
    sel.click(1, false, false);
    assert_eq!(labels(sel.pick(&done)), ["b"]);
    sel.click(3, true, false);
    assert_eq!(labels(sel.pick(&done)), ["b", "d"]);
    sel.click(1, false, true);
    assert_eq!(labels(sel.pick(&done)), ["b", "c", "d"]);
    sel.click(2, true, false);
    assert_eq!(labels(sel.pick(&done)), ["b", "d"]);
    // After undoing to two steps, only "b" is still done.
    assert_eq!(labels(sel.pick(&done[..2])), ["b"]);
    sel.click(3, true, false);
    sel.click(1, true, false);
    assert!(sel.pick(&done[..2]).is_empty());
}

#[test]
fn word_at() {
    let cs: Vec<char> = "ab cd, e\rf".chars().collect();
    assert_eq!(session::word_at(&cs, 0), (0, 2));
    assert_eq!(session::word_at(&cs, 1), (0, 2));
    assert_eq!(session::word_at(&cs, 2), (2, 3));
    assert_eq!(session::word_at(&cs, 4), (3, 5));
    assert_eq!(session::word_at(&cs, 5), (5, 6));
    assert_eq!(session::word_at(&cs, 8), (8, 9));
    assert_eq!(session::word_at(&cs, 99), (9, 10));
    assert_eq!(session::word_at(&[], 0), (0, 0));
}

/// The Accessibility panel: an instance's and the document's settings, each one
/// History step whose JSFL replays to the same document.
#[test]
fn accessibility_panel() {
    use ide_command::accessibility::Field;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    let start = (*s.doc).clone();
    let skip = s.history.done().len();
    for f in [
        Field::Name("Go".into()),
        Field::TabIndex(3),
        Field::Children(false),
    ] {
        s.set_accessibility(f).unwrap();
    }
    s.selection.clear();
    s.set_accessibility(Field::Description("About".into()))
        .unwrap();
    s.set_accessibility(Field::Accessible(false)).unwrap();
    // Off: the other fields change nothing (as in legacy 5.5).
    let n = s.history.done().len();
    s.set_accessibility(Field::Name("ignored".into())).unwrap();
    assert_eq!(s.history.done().len(), n);
    let p = s.path(ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    });
    let Some(ide_model::PageElement::SymbolInstance(i)) = ide_command::element(&s.doc, &p) else {
        panic!("an instance")
    };
    assert_eq!(
        (i.acc_name.as_deref(), i.tab_index, i.force_simple),
        (Some("Go"), Some(3), Some(true))
    );
    let steps = &s.history.done()[skip..];
    let (script, missing) = jsfl::script(steps);
    assert_eq!(missing, 0, "{script}");
    let script = format!(
        "var d = fl.getDocumentDOM(); d.selection = [d.getTimeline().layers[0].frames[0].elements[0]];\n{script}"
    );
    let out = ide_jsfl::run_with_documents(
        &script,
        Box::new(ide_jsfl::NoFiles),
        None,
        vec![("t".into(), start)],
    );
    assert_eq!(out.error, None, "{script}");
    let r = &out.documents[0].1;
    let xml = |d: &ide_model::Document| {
        let mut dom = d.dom.clone();
        dom.timelines = None;
        (
            ide_model::XmlNode::to_xml(&dom).attrs,
            ide_command::element(d, &p).map(|e| ide_model::XmlNode::to_xml(e).attrs),
        )
    };
    assert_eq!(xml(r), xml(&s.doc), "{script}");
}

/// The Components panel places a component (copied in with what it uses, selected);
/// the Component Inspector sets its parameters, one History step each, and the
/// recorded JSFL replays them.
#[test]
fn components_and_inspector() {
    let dom = r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" currentTimeline="1">
     <symbols>
          <Include href="Comp.xml"/>
     </symbols>
     <timelines>
          <DOMTimeline name="Scene 1"><layers><DOMLayer name="Layer 1"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer></layers></DOMTimeline>
     </timelines>
</DOMDocument>"#;
    let comp = r#"<DOMComponentItem xmlns="http://ns.adobe.com/xfl/2008/" name="Comp"><timeline><DOMTimeline name="Comp"><layers><DOMLayer name="a"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer></layers></DOMTimeline></timeline><parametersAsXML><![CDATA[   <property id="label">
      <Inspectable name="label" variable="label" category="" verbose="0" defaultValue="Label" type="String"/>
   </property>
   <property id="on">
      <Inspectable name="on" variable="on" category="" verbose="0" defaultValue="false" type="Boolean"/>
   </property>
]]></parametersAsXML></DOMComponentItem>"#;
    let src = ide_model::Document::load(&ide_xfl::XflFiles::from_files([
        ("DOMDocument.xml".to_owned(), dom.as_bytes().to_vec()),
        ("LIBRARY/Comp.xml".to_owned(), comp.as_bytes().to_vec()),
    ]))
    .unwrap();
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.add_component(&src, "Comp").unwrap();
    assert_eq!(s.selection.len(), 1);
    let start = (*s.doc).clone();
    let skip = s.history.done().len();
    app.status.clear();
    app.run(
        &ctx,
        Command::Panel(panels::Act::ComponentParam("label".into(), "Go".into())),
    );
    app.run(
        &ctx,
        Command::Panel(panels::Act::ComponentParam("on".into(), "true".into())),
    );
    assert_eq!(app.status, "");
    let s = app.session.as_mut().unwrap();
    let p = s.path(s.selection[0]);
    let ps = ide_command::component::params(&s.doc, &p).unwrap();
    assert_eq!((ps[0].value.as_str(), ps[1].value.as_str()), ("Go", "true"));
    let steps = &s.history.done()[skip..];
    let (script, missing) = jsfl::script(steps);
    assert_eq!(missing, 0, "{script}");
    let script = format!(
        "var d = fl.getDocumentDOM(); d.selection = [d.getTimeline().layers[0].frames[0].elements[0]];\n{script}"
    );
    let out = ide_jsfl::run_with_documents(
        &script,
        Box::new(ide_jsfl::NoFiles),
        None,
        vec![("t".into(), start)],
    );
    assert_eq!(out.error, None, "{script}");
    assert_eq!(
        ide_command::component::params(&out.documents[0].1, &p).unwrap(),
        ps,
        "{script}"
    );
    // Find and Replace: the parameters' values, not their names; a Boolean is found but not
    // replaced.
    use ide_command::find::{self, Query, Replacement, Scope, TextQuery};
    let q = |t: &str| {
        Query::Text(TextQuery {
            find: t.into(),
            ..Default::default()
        })
    };
    let doc = &out.documents[0].1;
    let rows = |t: &str| find::find(doc, Scope::Document, &q(t), None).unwrap();
    let found = rows("go");
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].matched.as_str(), found[0].kind),
        ("Go", "Component Data")
    );
    assert!(found[0].location.starts_with("Scene 'Scene 1' -> Layer '"));
    assert_eq!(rows("true").len(), 1);
    assert!(rows("label").is_empty());
    let all = |t: &str, with: &str| {
        let with = Replacement::Text(with.into());
        find::replace_all(doc, Scope::Document, &q(t), &with, None, 0).unwrap()
    };
    assert!(all("true", "x").1.is_empty());
    let (cmd, shown) = all("o", "o & o");
    assert_eq!(shown.len(), 1);
    let mut doc = doc.clone();
    ide_command::apply(&mut doc, &cmd).unwrap();
    let ps = ide_command::component::params(&doc, &p).unwrap();
    assert_eq!(
        (ps[0].value.as_str(), ps[1].value.as_str()),
        ("Go & o", "true")
    );
}

/// Code Snippets: a snippet goes on an Actions layer made at the top, its
/// instance_name_here the selected instance's name (named movieClip_1 if it had none),
/// and added again its fl_ names are numbered.
#[test]
fn code_snippets() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    let one = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![one];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    let sn = snippets::Snippet {
        title: "Click".into(),
        description: String::new(),
        requires_symbol: true,
        code: "\ninstance_name_here.addEventListener(MouseEvent.CLICK, fl_Click);\n".into(),
        min_as: Some(3),
        max_as: None,
        path: Vec::new(),
    };
    app.run_script_now("Click", &snippets::script(&sn));
    assert_eq!(app.output.text, "", "{}", app.status);
    let s = app.session.as_mut().unwrap();
    // Again, on the instance (now on layer 1).
    s.selection = vec![ide_render::ElementRef { layer: 1, ..one }];
    app.run_script_now("Click", &snippets::script(&sn));
    let s = app.session.as_ref().unwrap();
    let tl = s.doc.timeline(&ide_model::TimelineRef::Scene(0)).unwrap();
    let layers: Vec<_> = tl.layers.iter().flat_map(|l| l.iter()).collect();
    assert_eq!(layers[0].name.as_deref(), Some("Actions"));
    let code = layers[0]
        .frames
        .as_ref()
        .unwrap()
        .iter()
        .next()
        .unwrap()
        .script()
        .unwrap();
    // The first insert kept as it was: JSFL's actionScript gives a script as it is (legacy 5.5 gave
    // its line ends as CRLF, so a second insert wrote them back so).
    assert_eq!(
        code,
        "\nmovieClip_1.addEventListener(MouseEvent.CLICK, fl_Click);\n\
             \nmovieClip_1.addEventListener(MouseEvent.CLICK, fl_Click_2);\n"
    );
    assert_eq!(
        ide_command::persistent::get(&s.doc, "Click"),
        Some(ide_command::persistent::Value::Integer(3))
    );
}

/// Info panel W and H scale the selection, its top-left corner staying put.
#[test]
fn info_panel_resize() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(2000, 1000, 4000, 2000, 1, 1),
    )
    .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    let b0 = panels::selection_bounds(s).unwrap();
    app.run(&ctx, Command::Panel(panels::Act::Resize(2.0, 1.0, false)));
    let s = app.session.as_mut().unwrap();
    let b1 = panels::selection_bounds(s).unwrap();
    // (The stroke is in the bounds and doesn't scale with the shape.)
    assert!(
        ((b1.2 - b1.0) - 2.0 * (b0.2 - b0.0)).abs() < 1.0,
        "{b0:?} {b1:?}"
    );
    assert!(
        (b1.0 - b0.0).abs() < 0.1 && (b1.1 - b0.1).abs() < 0.1,
        "{b0:?} {b1:?}"
    );
}

/// Edit ▸ Timeline ▸ Copy/Cut/Paste Layers: pasted above the current layer, names and
/// colours as they were; the steps replay through their JSFL.
#[test]
fn copy_paste_layers() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    s.selected_layer = Some(0);
    s.layer_action(session::LayerAction::Copy).unwrap();
    s.layer_action(session::LayerAction::Paste).unwrap();
    let names = |s: &Session| -> Vec<String> {
        s.timeline()
            .and_then(|t| t.layers.as_ref())
            .map(|l| {
                l.iter()
                    .map(|x| x.name.clone().unwrap_or_default())
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(names(s), vec!["Layer 1", "Layer 1"]);
    s.selected_layer = Some(1);
    s.layer_action(session::LayerAction::Cut).unwrap();
    assert_eq!(names(s).len(), 1);
}

/// Edit ▸ Timeline ▸ Copy Motion as ActionScript 3.0 writes legacy 5.5's code (moved, turned,
/// scaled, faded, blurred; instance "ball").
#[test]
fn copy_motion_as_as3() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    let one = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![one];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::MotionTween).unwrap();
    let tl = ide_model::TimelineRef::Scene(0);
    // The probe's motion (30 frames) and a blur, on an instance named "ball".
    let core = ide_xfl::xml::parse(include_bytes!("../tests/data/motion_as3_core.xml")).unwrap();
    let (fp, _) = ide_command::motion::span_at(&s.doc, &tl, 0, 0).unwrap();
    let c = ide_command::motion::paste(&s.doc, &tl, 0, 0, &{
        let mut x = ide_xfl::xml::Element::new("motionObjectXML");
        x.children.push(ide_xfl::xml::Node::Element(core));
        x
    })
    .unwrap();
    s.edit("t", c).unwrap();
    s.selection = vec![one];
    s.set_frame(0);
    let p = s.path(one);
    let mut e = ide_command::element(&s.doc, &p).unwrap().clone();
    if let ide_model::PageElement::SymbolInstance(i) = &mut e {
        i.name = Some("ball".into());
        let mut l = ide_model::List::new("filters");
        l.items = vec![ide_model::Item::Typed(ide_command::filters::new_filter(
            "BlurFilter",
        ))];
        i.filters = Some(l);
    }
    s.edit(
        "t",
        ide_command::Command::Replace {
            path: p,
            element: Box::new(e),
        },
    )
    .unwrap();
    let ours = ide_command::motion_as3::code(&s.doc, &fp).unwrap();
    let theirs = include_str!("../tests/data/motion_as3.as");
    let (a, b): (Vec<&str>, Vec<&str>) = (ours.lines().collect(), theirs.lines().collect());
    assert_eq!(a.len(), b.len(), "{ours}");
    for (x, y) in a.iter().zip(&b) {
        let tol = if y.contains("\"x\"") || y.contains("\"y\"") {
            0.01
        } else if y.contains("\"scale") {
            3e-6
        } else if y.contains("\"skew") {
            1e-4
        } else {
            0.0
        };
        if tol > 0.0 {
            // Legacy 5.5's path sampling (within 0.01 px) and approximate trigonometry.
            let nums = |l: &str| -> Vec<f64> {
                l[l.find('[').unwrap() + 1..l.find(']').unwrap()]
                    .split(',')
                    .map(|v| v.parse().unwrap())
                    .collect()
            };
            for (p, q) in nums(x).iter().zip(nums(y)) {
                assert!((p - q).abs() <= tol, "{x}\n{y}");
            }
        } else {
            assert_eq!(x, y);
        }
    }
}

/// The span menu's commands through the session: Split Motion (greyed on the span's first
/// frame and on the whole span), Join Motions, 3D Tween on and off, Reverse Path, Convert
/// to Frame by Frame Animation.
#[test]
fn stroke_pasted_onto_a_span_is_its_path() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 400, 400, 1, 1))
        .unwrap();
    let one = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![one];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    s.selected_layer = Some(0);
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::MotionTween).unwrap();
    // A line on a new layer above, (100,120) -> (400,40), copied.
    s.layer_action(session::LayerAction::New(ide_command::layers::Kind::Normal))
        .unwrap();
    s.set_frame(0);
    s.draw_shape("Line", &ide_geom::ops::line(2000, 2400, 8000, 800, 1))
        .unwrap();
    s.select_all();
    s.selection.retain(|er| er.layer == 0);
    let clip = s.copy_selection().unwrap();
    // Frame 10 of the span (now layer 1) selected; Paste.
    s.select_frames((1, 1), (9, 10));
    assert!(s.paste_path(&clip).unwrap());
    assert_eq!(s.history.done().last().unwrap().label, "Paste");
    let fp = ide_command::FramePath {
        timeline: s.current().timeline.clone(),
        layer: 1,
        keyframe: 0,
        group: Vec::new(),
    };
    let m =
        ide_tween::xfl::motion_object(ide_command::frame_ref_pub(&s.doc, &fp).unwrap()).unwrap();
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5;
    let end = m.duration - 1.0;
    assert!(near(m.offset(0.0), (0.0, 0.0)), "{:?}", m.offset(0.0));
    assert!(near(m.offset(end), (300.0, -80.0)), "{:?}", m.offset(end));
    // Even speed along it.
    assert!(
        near(m.offset(end / 2.0), (150.0, -40.0)),
        "{:?}",
        m.offset(end / 2.0)
    );
    // The line stays on its layer; a frame elsewhere pastes as before.
    s.frame_sel = None;
    s.selected_layer = Some(0);
    assert!(!s.paste_path(&clip).unwrap());
}

/// Soften Fill Edges', Expand Fill's and Magic Wand Settings' fields at OK: legacy 5.5's alerts out
/// of range, the numbers taken within.
#[test]
fn soften_fields_alert_as_legacy() {
    let ctx = egui::Context::default();
    let typed = |name: &str, t: &str| {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(("range-field", name)), t.to_owned()))
    };
    typed("soften distance", "9999");
    assert_eq!(
        soften_take(&ctx, 4.0, 4),
        Err("Please enter a number between 1.00 and 144.00 px.".into())
    );
    typed("soften distance", "4 px");
    typed("soften steps", "9999");
    assert_eq!(
        soften_take(&ctx, 4.0, 4),
        Err("Please enter a number between 1 and 50.".into())
    );
    typed("soften steps", "12");
    assert_eq!(soften_take(&ctx, 4.0, 4), Ok((4.0, 12)));
    // Expand Fill and Magic Wand Settings.
    assert_eq!(
        EXPAND_DISTANCE.message(),
        "Please enter a number between 0.05 and 144.00 px."
    );
    assert_eq!(EXPAND_DISTANCE.parse("0.05 px"), Some(0.05));
    assert_eq!(EXPAND_DISTANCE.parse("9999"), None);
    assert_eq!(
        WAND_THRESHOLD.message(),
        "Please enter a number between 0 and 200."
    );
    assert_eq!(WAND_THRESHOLD.parse("0"), Some(0.0));
    assert_eq!(WAND_THRESHOLD.parse("9999"), None);
}

/// The Transform panel on several instances: each given the field, all about the middle of the
/// selection's box, as legacy 5.5 (Box 60 × 40, centre registration, at (100, 100) and (300, 200)).
#[test]
fn transform_panel_on_several_instances() {
    use ide_command::transform::Prop;
    let mk = || {
        let ctx = egui::Context::default();
        let mut app = App::headless();
        app.run(&ctx, Command::New);
        let s = app.session.as_mut().unwrap();
        s.object_drawing = true;
        s.draw_shape(
            "Rectangle",
            &ide_geom::ops::rect(1400, 1600, 2600, 2400, 1, 1),
        )
        .unwrap();
        s.selection = vec![ide_render::ElementRef {
            layer: 0,
            keyframe: 0,
            element: 0,
        }];
        s.convert_to_symbol(
            "Box",
            ide_command::symbol::Kind::MovieClip,
            ide_command::symbol::Registration { col: 1, row: 1 },
            1,
        )
        .unwrap();
        s.place_item("Box", Some((300.0, 200.0))).unwrap();
        s.selection = (0..2)
            .map(|k| ide_render::ElementRef {
                layer: 0,
                keyframe: 0,
                element: k,
            })
            .collect();
        app
    };
    let places = |app: &App| -> Vec<(f64, f64, f64)> {
        let s = app.session.as_ref().unwrap();
        (0..2)
            .map(|k| {
                let p = s.path(ide_render::ElementRef {
                    layer: 0,
                    keyframe: 0,
                    element: k,
                });
                let m =
                    ide_command::transform::panel_matrix(ide_command::element(&s.doc, &p).unwrap());
                (m[0], m[4], m[5])
            })
            .collect()
    };
    let close = |a: &[(f64, f64, f64)], b: &[(f64, f64, f64)]| {
        a.iter().zip(b).all(|(x, y)| {
            (x.0 - y.0).abs() < 1e-3 && (x.1 - y.1).abs() < 0.06 && (x.2 - y.2).abs() < 0.06
        })
    };
    let mut app = mk();
    assert_eq!(places(&app), [(1.0, 100.0, 100.0), (1.0, 300.0, 200.0)]);
    let s = app.session.as_mut().unwrap();
    s.set_transform_props(&[(Prop::Rotation, 30.0)]).unwrap();
    let got = places(&app);
    let c = 0.866027832031;
    assert!(
        close(&got, &[(c, 138.4, 56.7), (c, 261.6, 243.3)]),
        "{got:?}"
    );
    let mut app = mk();
    app.session
        .as_mut()
        .unwrap()
        .set_transform_props(&[(Prop::ScaleX, 2.0)])
        .unwrap();
    let got = places(&app);
    assert!(
        close(&got, &[(2.0, 0.0, 100.0), (2.0, 400.0, 200.0)]),
        "{got:?}"
    );
}

/// With a Library list focused, the Edit menu's Cut, Copy, Paste and Clear go to it as its keys do,
/// Duplicate and Import to Stage are greyed (legacy 5.5).
#[test]
fn edit_menu_on_the_focused_library() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    assert!(!app.menu_enabled("Edit", "Copy"));
    assert!(app.menu_enabled("File", "Import ▸ Import to Stage…"));
    // Not focused: Copy is the stage's (nothing for the Library).
    assert!(!library::menu_command(&ctx, library::ListKey::Copy(false)));
    app.library_focus = true;
    assert!(app.menu_enabled("Edit", "Copy") && app.menu_enabled("Edit", "Clear"));
    assert!(!app.menu_enabled("Edit", "Duplicate"));
    assert!(!app.menu_enabled("File", "Import ▸ Import to Stage…"));
    let nr = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("library-focus"), (0u32, nr)));
    let steps = app.session.as_ref().unwrap().history.done().len();
    app.run(&ctx, Command::Delete);
    app.run(&ctx, Command::Copy);
    let keys = ctx.data(|d| d.get_temp::<Vec<library::ListKey>>(egui::Id::new("library-keys")));
    assert_eq!(
        keys,
        Some(vec![
            library::ListKey::Delete,
            library::ListKey::Copy(false)
        ])
    );
    assert_eq!(app.session.as_ref().unwrap().history.done().len(), steps);
}

/// Frames of motion tweens on several layers: of the span commands only Split Motion, which splits
/// each layer's span at that frame, one step (legacy 5.5).
#[test]
fn motion_span_commands_over_layers() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    }];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    s.selected_layer = Some(0);
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::MotionTween).unwrap();
    s.selected_layer = Some(0);
    s.layer_action(session::LayerAction::Duplicate).unwrap();
    let spans = |s: &Session| -> Vec<Vec<(u32, u32)>> {
        let tl = s.timeline().unwrap();
        tl.layers
            .iter()
            .flat_map(|l| l.iter())
            .map(|l| {
                l.frames
                    .iter()
                    .flat_map(|f| f.iter())
                    .map(|f| (f.index.unwrap_or(0), f.duration()))
                    .collect()
            })
            .collect()
    };
    assert_eq!(spans(s), [vec![(0, 24)], vec![(0, 24)]]);
    // One frame on one layer: all of them; on both: only Split Motion.
    s.select_frames((0, 0), (5, 6));
    for a in [
        FrameAction::SplitMotion,
        FrameAction::CopyProperties,
        FrameAction::ReverseKeyframes,
    ] {
        assert!(s.frame_action_enabled(a), "{a:?}");
    }
    s.frame_action(FrameAction::CopyProperties).unwrap();
    s.select_frames((0, 1), (5, 6));
    assert!(s.frame_action_enabled(FrameAction::SplitMotion));
    for a in [
        FrameAction::CopyProperties,
        FrameAction::PasteProperties,
        FrameAction::ReverseKeyframes,
        FrameAction::CopyMotion,
    ] {
        assert!(!s.frame_action_enabled(a), "{a:?}");
    }
    s.select_frames((0, 1), (0, 24));
    assert!(!s.frame_action_enabled(FrameAction::CopyMotion));
    assert!(!s.frame_action_enabled(FrameAction::ReverseKeyframes));
    s.select_frames((0, 1), (5, 6));
    let steps = s.history.done().len();
    s.frame_action(FrameAction::SplitMotion).unwrap();
    assert_eq!(spans(s), [vec![(0, 5), (5, 19)], vec![(0, 5), (5, 19)]]);
    assert_eq!(s.history.done().len(), steps + 1);
    assert_eq!(s.history.done().last().unwrap().label, "Split Motion");
}

#[test]
fn motion_span_commands() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    let one = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![one];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    s.selected_layer = Some(0);
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::MotionTween).unwrap();
    s.set_frame(23);
    s.selection = vec![one];
    s.move_selection(100.0, 0.0);
    let spans = |s: &Session| -> Vec<(u32, u32, bool)> {
        let tl = s.timeline().unwrap();
        let l = tl.layers.as_ref().unwrap().iter().next().unwrap();
        l.frames
            .iter()
            .flat_map(|f| f.iter())
            .map(|f| {
                (
                    f.index.unwrap_or(0),
                    f.duration(),
                    f.motion_object.is_some(),
                )
            })
            .collect()
    };
    // A click selects one frame; a double-click the whole span, which a click inside keeps (the
    // playhead where clicked); Cmd/Ctrl-click one frame; on a plain keyframe a click selects one
    // frame.
    s.click_frame(0, 9, false);
    assert_eq!(s.frame_sel.map(|x| x.frames), Some((9, 10)));
    s.select_span(0, 9);
    assert_eq!(s.frame_sel.map(|x| x.frames), Some((0, 24)));
    s.click_frame(0, 14, false);
    assert_eq!(s.frame_sel.map(|x| x.frames), Some((0, 24)));
    assert_eq!(s.current().frame, 14);
    s.click_frame(0, 9, true);
    assert_eq!(s.frame_sel.map(|x| x.frames), Some((9, 10)));
    s.click_frame(0, 30, false);
    assert_eq!(s.frame_sel.map(|x| x.frames), Some((30, 31)));
    // Split at frame 10: not on the span's first frame, nor with the whole span.
    s.select_frames((0, 0), (0, 1));
    assert!(!s.frame_action_enabled(FrameAction::SplitMotion));
    s.select_frames((0, 0), (0, 24));
    assert!(!s.frame_action_enabled(FrameAction::SplitMotion));
    assert!(!s.frame_action_enabled(FrameAction::JoinMotions));
    s.select_frames((0, 0), (9, 10));
    assert!(s.frame_action_enabled(FrameAction::SplitMotion));
    s.frame_action(FrameAction::SplitMotion).unwrap();
    assert_eq!(spans(s), [(0, 9, true), (9, 15, true)]);
    assert_eq!(s.history.done().last().unwrap().label, "Split Motion");
    // Joined again: one span, the path still reaching the end.
    s.select_frames((0, 0), (0, 24));
    assert!(s.frame_action_enabled(FrameAction::JoinMotions));
    s.frame_action(FrameAction::JoinMotions).unwrap();
    assert_eq!(spans(s), [(0, 24, true)]);
    let tl = ide_model::TimelineRef::Scene(0);
    let (fp, _) = ide_command::motion::span_at(&s.doc, &tl, 0, 0).unwrap();
    let end = ide_command::motion::matrix_at(&s.doc, &fp, 23).unwrap();
    let start = ide_command::motion::matrix_at(&s.doc, &fp, 0).unwrap();
    assert!(
        (end[4] - start[4] - 100.0).abs() < 0.06,
        "{start:?} {end:?}"
    );
    // 3D Tween ticks and unticks; Reverse Path; then one keyframe per frame.
    s.select_frames((0, 0), (3, 4));
    s.frame_action(FrameAction::Tween3D).unwrap();
    assert!(s.is_3d_tween());
    s.frame_action(FrameAction::Tween3D).unwrap();
    assert!(!s.is_3d_tween());
    s.frame_action(FrameAction::ReversePath).unwrap();
    let (fp, _) = ide_command::motion::span_at(&s.doc, &tl, 0, 0).unwrap();
    let rs = ide_command::motion::matrix_at(&s.doc, &fp, 0).unwrap();
    assert!((rs[4] - end[4]).abs() < 0.06, "{rs:?} {end:?}");
    // By property: a Rotation key at 6, View Keyframes ▸ Rotation off and on again, Copy
    // Properties at 23 pasted at 12 (greyed on the whole span).
    use ide_command::motion_span::Kind;
    use session::ViewKeys;
    s.select_frames((0, 0), (5, 6));
    s.frame_action(FrameAction::InsertKeyOf(Kind::Rotation))
        .unwrap();
    let (fp, _) = ide_command::motion::span_at(&s.doc, &tl, 0, 0).unwrap();
    let marks = |s: &Session| {
        ide_command::motion_span::key_offsets(ide_command::frame_ref_pub(&s.doc, &fp).unwrap())
    };
    assert!(marks(s).contains(&5), "{:?}", marks(s));
    s.frame_action(FrameAction::ViewKeys(ViewKeys::Kind(Kind::Rotation)))
        .unwrap();
    assert!(!marks(s).contains(&5));
    assert_eq!(s.span_view().0 & Kind::Rotation.bits(), 0);
    s.frame_action(FrameAction::ViewKeys(ViewKeys::All))
        .unwrap();
    assert!(marks(s).contains(&5));
    s.frame_action(FrameAction::ClearKeyOf(Kind::Rotation))
        .unwrap();
    assert!(!marks(s).contains(&5));
    assert!(!s.frame_action_enabled(FrameAction::PasteProperties));
    s.select_frames((0, 0), (23, 24));
    s.frame_action(FrameAction::CopyProperties).unwrap();
    s.select_frames((0, 0), (11, 12));
    assert!(s.frame_action_enabled(FrameAction::PasteProperties));
    s.frame_action(FrameAction::PasteProperties).unwrap();
    assert!(marks(s).contains(&11));
    s.select_frames((0, 0), (0, 24));
    assert!(!s.frame_action_enabled(FrameAction::CopyProperties));
    s.select_frames((0, 0), (3, 4));
    s.frame_action(FrameAction::FrameByFrame).unwrap();
    let f = spans(s);
    assert_eq!(f.len(), 24);
    assert!(f.iter().all(|&(_, d, m)| d == 1 && !m));
    assert!(!s.frame_action_enabled(FrameAction::ReverseKeyframes));
}

/// Insert ▸ Motion Tween on a one-frame keyframe makes a one-second tween; moving and
/// turning the instance later in it keys the tween, which draws in between; the steps
/// replay through their JSFL; Remove Tween leaves the plain span.
/// Editing a drawing object: double-click opens it as a group ("Double Click"), an oval drawn
/// inside merges with it, leaving makes one drawing object of both and one undo step; left
/// unchanged, no step. A primitive asks first and becomes a drawing object; text inside asks, and
/// OK leaves a group.
#[test]
fn drawing_object_edit_mode() {
    use ide_model::PageElement;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let er = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    let new = |app: &mut App, js: &str| {
        app.run(&ctx, Command::New);
        let s = app.session.as_mut().unwrap();
        s.run_jsfl(js).unwrap();
        s.selection.clear();
        s.history.clear();
    };
    let only = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let p = ide_command::FramePath {
            timeline: ide_model::TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        let l = ide_command::list_ref(&s.doc, &p).flatten().unwrap();
        assert_eq!(l.items.len(), 1);
        match &l.items[0] {
            ide_model::Item::Typed(e) => e.clone(),
            _ => panic!(),
        }
    };
    let rect = "var d = fl.getDocumentDOM(); fl.objectDrawingMode = true;
            d.addNewRectangle({left:100, top:150, right:250, bottom:250}, 0);
            fl.objectDrawingMode = false;";
    new(&mut app, rect);
    let before = only(&app);
    // Left unchanged: no step, the same drawing object.
    let s = app.session.as_mut().unwrap();
    assert!(s.enter_drawing(er));
    assert!(matches!(only(&app), PageElement::Group(_)));
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.history.done().len(), 1);
    assert!(s.exit_group());
    assert_eq!(s.history.done().len(), 0);
    assert_eq!(only(&app), before);
    // An oval drawn inside: one drawing object of both, one step; undo puts it back.
    let s = app.session.as_mut().unwrap();
    assert!(s.enter_drawing(er));
    s.draw_shape("Oval", &ide_geom::ops::oval(4000, 4000, 6000, 6000, 1, 1))
        .unwrap();
    // Saved meanwhile: a drawing object, not the group it is held as.
    let saved = s.saved_doc();
    let top = ide_command::ElementPath {
        timeline: ide_model::TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        element: vec![0],
    };
    let saved = ide_command::element(&saved, &top);
    assert!(matches!(saved, Some(PageElement::Shape(x)) if x.is_drawing_object == Some(true)));
    assert!(s.exit_group());
    assert_eq!(s.history.done().len(), 1);
    let PageElement::Shape(sh) = only(&app) else {
        panic!()
    };
    assert_eq!(sh.is_drawing_object, Some(true));
    let s = app.session.as_mut().unwrap();
    let (x0, y0, x1, y1) = s.element_bounds(er).unwrap();
    let (w, h) = (x1 - x0, y1 - y0);
    assert!(
        (w - 200.0).abs() < 1.5 && (h - 150.0).abs() < 1.5,
        "{w} {h}"
    );
    s.undo();
    assert_eq!(only(&app), before);
    // Undoing "Double Click" while inside leaves the edit mode.
    let s = app.session.as_mut().unwrap();
    assert!(s.enter_drawing(er));
    s.undo();
    assert!(s.current().group.is_none());
    assert_eq!(only(&app), before);
    // Text inside: asked on leaving; Cancel stays, OK leaves a group.
    let s = app.session.as_mut().unwrap();
    assert!(s.enter_drawing(er));
    let f = s.draw_frame().unwrap();
    let mut list = ide_command::list_ref(&s.doc, &f).flatten().unwrap().clone();
    list.push(PageElement::Text(Default::default()));
    s.edit(
        "Text",
        ide_command::Command::SetElements {
            frame: f,
            elements: Some(list),
        },
    )
    .unwrap();
    assert!(s.exit_group());
    let p = s.warning.take().expect("asked");
    assert_eq!(p.which, prefs::WARN_DRAWING_TO_GROUP);
    app.warn(&ctx, p.clone());
    app.answer(&ctx, false);
    assert!(app.session.as_ref().unwrap().current().group.is_some());
    app.warn(&ctx, p);
    app.answer(&ctx, true);
    let s = app.session.as_ref().unwrap();
    assert!(s.current().group.is_none());
    assert_eq!(s.history.done().last().unwrap().label, "Exit Edit Mode");
    assert!(matches!(only(&app), PageElement::Group(_)));
    // A primitive: asked; OK makes it a drawing object, open; leaving keeps it one.
    new(
        &mut app,
        "fl.getDocumentDOM().addNewPrimitiveRectangle({left:100, top:150, right:250, bottom:250}, 0);",
    );
    assert!(matches!(only(&app), PageElement::Primitive(_)));
    let s = app.session.as_mut().unwrap();
    assert!(s.enter_drawing(er));
    let p = s.warning.take().expect("asked");
    assert_eq!(p.which, prefs::WARN_TO_DRAWING_OBJECT);
    app.warn(&ctx, p);
    app.answer(&ctx, true);
    let s = app.session.as_mut().unwrap();
    assert!(s.current().group.is_some());
    assert!(s.exit_group());
    let PageElement::Shape(sh) = only(&app) else {
        panic!()
    };
    assert_eq!(sh.is_drawing_object, Some(true));
    assert_eq!(app.session.as_ref().unwrap().history.done().len(), 1);
}

/// The class ✓ / ✎ buttons' answers.
#[test]
fn class_buttons_as_legacy() {
    use ide_command::symbol::Kind;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let l = ide_command::library::ConvertLinkage {
        export_for_as: true,
        export_in_first_frame: true,
        class_name: "ball".into(),
        base_class: "flash.display.MovieClip".into(),
        ..Default::default()
    };
    let press = |app: &mut App, b| {
        app.class_alert = None;
        let t = app.class_button(
            b,
            ide_command::library::default_base_class(Kind::MovieClip),
            &l,
        );
        (app.class_alert.clone().map(|a| a.0), t)
    };
    let (a, _) = press(&mut app, ClassButton::Check(false));
    assert!(
        a.unwrap()
            .starts_with("A definition for this class could not be found")
    );
    let (a, _) = press(&mut app, ClassButton::Check(true));
    assert!(
        a.unwrap()
            .starts_with("The base class specified is a native class")
    );
    let (a, t) = press(&mut app, ClassButton::Edit(false));
    assert!(a.is_none());
    let t = t.unwrap();
    assert!(t.contains("public class ball extends MovieClip"), "{t}");
    app.session
        .as_mut()
        .unwrap()
        .run_jsfl("fl.getDocumentDOM().asVersion = 2;")
        .unwrap();
    let (a, t) = press(&mut app, ClassButton::Check(false));
    assert!(
        a.unwrap()
            .starts_with("This feature is not supported by ActionScript 2.0.")
    );
    assert!(t.is_none());
    assert!(
        app.class_alert.as_ref().unwrap().1,
        "with Publish Settings…"
    );
}

/// After Publish / Test Movie, RSL preloading's warning: OK only, its text as published; nothing
/// without one or with the warning off.
#[test]
fn rsl_preloading_warning_asked() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.rsl_preload_warning(&ctx, &ide_publish::Published::default());
    assert_eq!(app.asked(), None);
    let p = ide_publish::Published {
        rsl_warning: Some("Your content will not stream.\n\nx.swz for TLF Text\n".into()),
        ..Default::default()
    };
    app.rsl_preload_warning(&ctx, &p);
    assert_eq!(app.asked(), Some(prefs::WARN_RSL_PRELOAD));
    let ask = app.warn_ask.as_ref().unwrap();
    assert_eq!(ask.pending.buttons(), warnings::Buttons::Ok);
    assert_eq!(
        ask.pending.text,
        "Your content will not stream.\n\nx.swz for TLF Text"
    );
    app.answer(&ctx, true);
    assert_eq!(app.asked(), None);
    app.warn_skip = 1 << prefs::WARN_RSL_PRELOAD;
    app.rsl_preload_warning(&ctx, &p);
    assert_eq!(app.asked(), None);
}

/// Legacy 5.5's warnings, set up as the probe did it.
#[test]
fn warnings_as_legacy() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    let tl = ide_model::TimelineRef::Scene(0);
    let new = |app: &mut App, js: &str| {
        app.run(&ctx, Command::New);
        let s = app.session.as_mut().unwrap();
        s.run_jsfl(js).unwrap();
        s.selected_layer = Some(0);
        s.select_frames((0, 0), (0, 1));
    };
    let span = |app: &App| {
        let s = app.session.as_ref().unwrap();
        ide_command::motion::span_at(&s.doc, &tl, 0, 0)
            .and_then(|(fp, _)| Some(ide_command::frame_ref_pub(&s.doc, &fp)?.clone()))
    };
    // A frame script: the motion tween can't be made (OK only).
    let boxed = "var d = fl.getDocumentDOM();
            d.addNewRectangle({left:100, top:100, right:200, bottom:180}, 0);
            d.selectAll(); d.convertToSymbol('movie clip', 'box', 'top left');";
    new(
        &mut app,
        &format!("{boxed} d.getTimeline().layers[0].frames[0].actionScript = \"trace('hi');\";"),
    );
    app.run(&ctx, Command::Frames(FrameAction::MotionTween));
    assert_eq!(app.asked(), Some(prefs::WARN_MOTION_FRAME_SCRIPT));
    assert_eq!(
        app.warn_ask.as_ref().unwrap().pending.buttons(),
        warnings::Buttons::Ok
    );
    app.answer(&ctx, true);
    assert!(span(&app).is_none());
    // An AS2 clip with its own script: told, then tweened for a second.
    new(
        &mut app,
        &format!(
            "fl.getDocumentDOM().asVersion = 2; {boxed} d.selectAll();
                 d.selection[0].actionScript = \"on (press) {{ trace('x'); }}\";"
        ),
    );
    app.run(&ctx, Command::Frames(FrameAction::MotionTween));
    assert_eq!(app.asked(), Some(prefs::WARN_MOTION_TARGET_SCRIPT));
    app.answer(&ctx, true);
    assert_eq!(app.asked(), None);
    assert_eq!(span(&app).expect("a tween").duration(), 24);
    // Graphic for that clip: asked; OK drops the script.
    let s = app.session.as_mut().unwrap();
    let path = ide_command::motion::span_at(&s.doc, &tl, 0, 0).unwrap().0;
    let path = ide_command::ElementPath {
        timeline: path.timeline,
        layer: path.layer,
        keyframe: path.keyframe,
        element: vec![0],
    };
    let then = warnings::Then::InstanceBehavior {
        path: path.clone(),
        behavior: "graphic".into(),
    };
    app.warn(
        &ctx,
        warnings::Pending::new(prefs::WARN_SYMBOL_CONVERSION, then),
    );
    assert_eq!(app.asked(), Some(prefs::WARN_SYMBOL_CONVERSION));
    app.answer(&ctx, false);
    let inst = |app: &App| match ide_command::element(&app.session.as_ref().unwrap().doc, &path) {
        Some(ide_model::PageElement::SymbolInstance(i)) => i.clone(),
        e => panic!("{e:?}"),
    };
    assert!(inst(&app).script().is_some());
    let then = warnings::Then::InstanceBehavior {
        path: path.clone(),
        behavior: "graphic".into(),
    };
    app.warn(
        &ctx,
        warnings::Pending::new(prefs::WARN_SYMBOL_CONVERSION, then),
    );
    app.answer(&ctx, true);
    assert_eq!(inst(&app).symbol_type.as_deref(), Some("graphic"));
    assert!(inst(&app).script().is_none());
    // A symbol dropped onto a motion tween span: asked; OK makes it the target, alone.
    new(
        &mut app,
        &format!(
            "var e = fl.getDocumentDOM();
                 e.addNewOval({{left:300, top:100, right:360, bottom:160}});
                 e.selectAll(); e.convertToSymbol('movie clip', 'ball', 'top left');
                 e.deleteSelection(); {boxed}"
        ),
    );
    app.run(&ctx, Command::Frames(FrameAction::MotionTween));
    assert_eq!(app.asked(), None);
    let s = app.session.as_mut().unwrap();
    s.set_frame(10);
    let p = s.drop_warning("ball", (406.0, 192.0)).expect("asked");
    assert_eq!(p.which, prefs::WARN_REPLACE_TARGET);
    app.warn(&ctx, p);
    app.answer(&ctx, true);
    let f = span(&app).unwrap();
    let els: Vec<_> = f.elements.iter().flat_map(|l| l.iter()).collect();
    let [ide_model::PageElement::SymbolInstance(i)] = els[..] else {
        panic!("{els:?}");
    };
    assert_eq!(i.library_item_name.as_deref(), Some("ball"));
    assert_eq!(f.duration(), 24);
    // Input text in a font the document doesn't embed: the Output panel's line; dynamic
    // text needs none.
    let text = |kind: &str| {
        format!(
            "var d = fl.getDocumentDOM();
                 d.addNewText({{left:100, top:100, right:300, bottom:130}}, 'type here');
                 d.selectAll(); d.setElementProperty('textType', '{kind}');"
        )
    };
    new(&mut app, &text("input"));
    assert!(warnings::needs_embedded_fonts(
        &app.session.as_ref().unwrap().doc
    ));
    new(&mut app, &text("dynamic"));
    assert!(!warnings::needs_embedded_fonts(
        &app.session.as_ref().unwrap().doc
    ));
}

#[test]
fn tween_converts_after_asking() {
    // Insert ▸ Motion Tween on a shape: legacy 5.5 asks, then makes "Symbol 1" (a movie clip
    // registered top left) and tweens it for a second; two objects ask the multiple-selection
    // question.
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(1000, 1000, 3000, 2400, 1, 1),
    )
    .unwrap();
    s.selected_layer = Some(0);
    s.select_frames((0, 0), (0, 1));
    app.run(&ctx, Command::Frames(FrameAction::MotionTween));
    assert_eq!(app.asked(), Some(prefs::WARN_TWEEN_CONVERT));
    app.warn_ask = None;
    app.convert_and_tween();
    let s = app.session.as_mut().unwrap();
    let tl = ide_model::TimelineRef::Scene(0);
    let (fp, _) = ide_command::motion::span_at(&s.doc, &tl, 0, 0).expect("a tween");
    let f = ide_command::frame_ref_pub(&s.doc, &fp).unwrap();
    assert_eq!(f.duration(), 24);
    let els: Vec<_> = f.elements.iter().flat_map(|l| l.iter()).collect();
    let [ide_model::PageElement::SymbolInstance(i)] = els[..] else {
        panic!("{els:?}");
    };
    assert_eq!(i.library_item_name.as_deref(), Some("Symbol 1"));
    // Two drawing objects: the other question.
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    for x in [0, 4000] {
        s.draw_shape(
            "Rectangle",
            &ide_geom::ops::rect(x, 0, x + 1000, 1000, 1, 1),
        )
        .unwrap();
    }
    s.selected_layer = Some(0);
    s.select_frames((0, 0), (0, 1));
    app.run(&ctx, Command::Frames(FrameAction::MotionTween));
    assert_eq!(app.asked(), Some(prefs::WARN_TWEEN_MULTIPLE));
}

/// Its document, its edits, legacy 5.5's keys.
/// A document with `layers` (top first: name, custom, length, drawn) and, per layer, its
/// description as the probe's dump writes it.
#[cfg(test)]
fn layered(layers: &[(&str, bool, u32, bool)]) -> ide_model::Document {
    use ide_model::{Item, Layer, List, PageElement};
    let mut doc = ide_model::Document::new_blank("t");
    let tl = doc
        .timeline_mut(&ide_model::TimelineRef::Scene(0))
        .expect("scene");
    let mut list = List::new("layers");
    for &(name, own, len, drawn) in layers {
        let mut els = List::new("elements");
        if drawn {
            els.items
                .push(Item::Typed(PageElement::Shape(Default::default())));
        }
        let mut frames = List::new("frames");
        frames.items.push(Item::Typed(ide_model::Frame {
            index: Some(0),
            duration: (len > 1).then_some(len),
            elements: Some(els),
            ..Default::default()
        }));
        list.items.push(Item::Typed(Layer {
            name: Some(name.into()),
            auto_named: own.then_some(false),
            frames: Some(frames),
            ..Default::default()
        }));
    }
    tl.layers = Some(list);
    doc
}

#[cfg(test)]
fn layer_dump(s: &Session) -> Vec<String> {
    let t = s.timeline().unwrap();
    (t.layers.iter().flat_map(|l| l.iter()))
        .map(|l| {
            let spans: Vec<String> = (l.frames.iter().flat_map(|f| f.iter()))
                .map(|f| {
                    let n = f.elements.as_ref().map_or(0, |e| e.items.len());
                    let lab = f
                        .name
                        .as_ref()
                        .map(|n| format!("'{n}'"))
                        .unwrap_or_default();
                    format!("{}+{}:{n}{lab}", f.index.unwrap_or(0), f.duration())
                })
                .collect();
            format!("{} {}", l.name.as_deref().unwrap_or(""), spans.join(" "))
        })
        .collect()
}

/// Paste Frames, Duplicate Layers and labels over several layers, and frames from another document.
#[test]
fn several_layers_as_legacy() {
    let ctx = egui::Context::default();
    let tbm = [
        ("top", true, 13, true),
        ("mid", true, 9, true),
        ("bottom", true, 5, true),
    ];
    let zyx = [
        ("z", true, 28, true),
        ("y", true, 19, true),
        ("x", true, 10, true),
    ];
    // Copies frames 0..5 of every source layer, pastes on `layers` × `frames` of another
    // document; the result and the current layer.
    let paste = |src: &[(&str, bool, u32, bool)],
                 dst: &[(&str, bool, u32, bool)],
                 layers: (usize, usize),
                 frames: (u32, u32)| {
        let mut app = App::headless();
        app.set_document("a".into(), layered(src));
        let s = app.session.as_mut().unwrap();
        s.select_frames((0, src.len() - 1), (0, 5));
        app.run(&ctx, Command::Frames(FrameAction::CopyFrames));
        app.set_document("b".into(), layered(dst));
        let s = app.session.as_mut().unwrap();
        s.select_frames(layers, frames);
        let n = s.history.done().len();
        app.run(&ctx, Command::Frames(FrameAction::PasteFrames));
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.history.done().len(), n + 1, "{}", app.status);
        let sel = s.frame_sel.unwrap();
        assert_eq!((sel.layers, sel.frames), (layers, frames));
        (layer_dump(s), s.selected_layer.unwrap())
    };
    assert_eq!(
        paste(&tbm, &zyx, (0, 2), (4, 5)),
        (
            vec![
                "z 0+4:1 4+5:1 9+23:1".to_owned(),
                "y 0+4:1 4+5:1 9+14:1".into(),
                "x 0+4:1 4+5:1 9+5:1".into(),
            ],
            2
        )
    );
    assert_eq!(
        paste(&tbm, &zyx, (0, 1), (4, 5)),
        (
            vec![
                "z 0+4:1 4+5:1 9+23:1".to_owned(),
                "y 0+4:1 4+5:1 9+14:1".into(),
                "bottom 0+4:0 4+5:1".into(),
                "x 0+10:1".into(),
            ],
            2
        )
    );
    assert_eq!(
        paste(&tbm, &zyx, (0, 0), (2, 7)),
        (
            vec![
                "z 0+2:1 2+5:1 7+21:1".to_owned(),
                "mid 0+2:0 2+5:1".into(),
                "bottom 0+2:0 2+5:1".into(),
                "y 0+19:1".into(),
                "x 0+10:1".into(),
            ],
            2
        )
    );
    assert_eq!(
        paste(&[("s", true, 5, true)], &zyx, (0, 1), (4, 5)).0,
        ["z 0+4:1 4+5:1 9+23:1", "y 0+4:1 4+1:0 5+18:1", "x 0+10:1"]
    );
    let auto = [("Layer 2", false, 9, true), ("Layer 1", false, 5, true)];
    let blank = [
        ("Layer 3", false, 28, false),
        ("Layer 2", false, 28, false),
        ("Layer 1", false, 28, false),
    ];
    assert_eq!(
        paste(&auto, &blank, (1, 1), (4, 5)),
        (
            vec![
                "Layer 3 0+28:0".to_owned(),
                "Layer 2 0+4:0 4+28:1".into(),
                "Layer 4 0+4:0 4+5:1".into(),
                "Layer 1 0+28:0".into(),
            ],
            2
        )
    );
    // An auto-named layer takes the name only with nothing on it.
    assert_eq!(
        paste(&tbm, &[("Layer 1", false, 10, true)], (0, 0), (4, 5)).0,
        [
            "Layer 1 0+4:1 4+10:1",
            "mid 0+4:0 4+5:1",
            "bottom 0+4:0 4+5:1"
        ]
    );
    assert_eq!(
        paste(&tbm, &[("Layer 1", false, 1, false)], (0, 0), (0, 1)).0,
        ["top 0+5:1", "mid 0+5:1", "bottom 0+5:1"]
    );

    // Duplicate Layers on two of three, then their layers into another document.
    let mut app = App::headless();
    app.set_document("a".into(), layered(&tbm));
    let s = app.session.as_mut().unwrap();
    s.selected_layer = Some(0);
    s.layer_set = Some((vec![0, 2], 0));
    app.run(&ctx, Command::Layer(session::LayerAction::Duplicate));
    let s = app.session.as_mut().unwrap();
    let names = |s: &Session| -> Vec<String> {
        let d = layer_dump(s);
        d.iter()
            .map(|l| l.split(" 0+").next().unwrap().trim_end().to_owned())
            .collect()
    };
    assert_eq!(
        names(s),
        ["top copy", "bottom copy", "top", "mid", "bottom"]
    );
    assert_eq!(s.selected_layers(), [0, 1]);
    app.run(&ctx, Command::Layer(session::LayerAction::Copy));
    app.set_document("b".into(), layered(&zyx));
    app.session.as_mut().unwrap().selected_layer = Some(1);
    app.run(&ctx, Command::Layer(session::LayerAction::Paste));
    let s = app.session.as_mut().unwrap();
    assert_eq!(names(s), ["z", "top copy", "bottom copy", "y", "x"]);

    // Two dropped on a folder: both in it, in their order, still selected.
    s.selected_layer = Some(0);
    s.layer_action(session::LayerAction::New(ide_command::layers::Kind::Folder))
        .unwrap();
    s.selected_layer = Some(3);
    s.layer_set = Some((vec![1, 3], 3));
    s.layer_action(session::LayerAction::IntoFolder(0)).unwrap();
    let t = s.timeline().unwrap();
    let parents: Vec<_> = (t.layers.iter().flat_map(|l| l.iter()))
        .map(|l| l.parent_layer_index)
        .collect();
    assert_eq!(parents, [None, Some(0), Some(0), None, None, None]);
    assert_eq!(names(s)[1..], ["z", "bottom copy", "top copy", "y", "x"]);
    assert_eq!(s.selected_layers(), [1, 2]);
    while s.history.done().len() > 1 {
        s.undo();
    }

    // A label goes on every keyframe the selection touches.
    s.select_frames((3, 4), (4, 5));
    s.frame_action(FrameAction::InsertKeyframe).unwrap();
    s.select_frames((3, 4), (1, 6));
    s.label_frames(3, 0, Some("zz"), None).unwrap();
    assert_eq!(
        layer_dump(s)[3..],
        ["y 0+4:1'zz' 4+15:1'zz'", "x 0+4:1'zz' 4+6:1'zz'"]
    );
}

#[test]
fn motion_tweens() {
    use ide_command::color_effect::Effect;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.object_drawing = true;
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    let one = ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 0,
    };
    s.selection = vec![one];
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        Default::default(),
        1,
    )
    .unwrap();
    let start = (*s.doc).clone();
    let skip = s.history.done().len();
    s.selected_layer = Some(0);
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::MotionTween).unwrap();
    let tl = ide_model::TimelineRef::Scene(0);
    let (fp, _) = ide_command::motion::span_at(&s.doc, &tl, 0, 0).expect("a tween");
    let f = ide_command::frame_ref_pub(&s.doc, &fp).unwrap();
    assert_eq!(f.duration(), 24);
    // At frame 23: moved, turned, faded.
    s.set_frame(23);
    s.selection = vec![one];
    s.move_selection(100.0, 50.0);
    s.transform_selection(ide_command::transform::Op::Rotate(90.0))
        .unwrap();
    s.set_color_effect(Effect::Alpha(20.0)).unwrap();
    let m = ide_command::motion::matrix_at(&s.doc, &fp, 23).unwrap();
    let base = ide_command::motion::matrix_at(&s.doc, &fp, 0).unwrap();
    assert!((m[1] - 1.0).abs() < 1e-6, "{m:?}");
    let mid = ide_command::motion::matrix_at(&s.doc, &fp, 11).unwrap();
    assert!(mid[4] > base[4] && mid[4] < m[4], "{mid:?}");
    let steps = &s.history.done()[skip..];
    let (script, missing) = jsfl::script(steps);
    assert_eq!(missing, 0, "{script}");
    let script = format!(
            "var d = fl.getDocumentDOM(); d.selection = [d.getTimeline().layers[0].frames[0].elements[0]];\n{}",
            script.replace(
                "fl.getDocumentDOM().moveSelectionBy",
                "fl.getDocumentDOM().getTimeline().currentFrame = 23;\nfl.getDocumentDOM().selection = [fl.getDocumentDOM().getTimeline().layers[0].frames[0].elements[0]];\nfl.getDocumentDOM().moveSelectionBy"
            )
        );
    let out = ide_jsfl::run_with_documents(
        &script,
        Box::new(ide_jsfl::NoFiles),
        None,
        vec![("t".into(), start)],
    );
    assert_eq!(out.error, None, "{script}");
    let r = &out.documents[0].1;
    let xml = |d: &ide_model::Document| {
        ide_command::frame_ref_pub(d, &fp)
            .and_then(|f| f.motion_object.clone())
            .map(|e| String::from_utf8(ide_xfl::xml::XmlDoc::new(e).to_bytes()).unwrap())
    };
    assert_eq!(xml(r), xml(&s.doc), "{script}");
    // The Motion Editor keys and unkeys at the playhead.
    use motion_editor::MotionAct;
    s.motion_act(MotionAct::Goto(10)).unwrap();
    s.selection = vec![one];
    s.motion_act(MotionAct::Key("Scale_X".into(), 150.0))
        .unwrap();
    let sx = |s: &Session| {
        let f = ide_command::frame_ref_pub(&s.doc, &fp).unwrap();
        ide_tween::xfl::motion_object(f)
            .unwrap()
            .property("Scale_X")
            .unwrap()
            .keyframes
            .len()
    };
    assert_eq!(sx(s), 2);
    s.motion_act(MotionAct::Unkey("Scale_X".into())).unwrap();
    assert_eq!(sx(s), 1);
    // Eases: Properties ▸ Ease over every property, then the Motion Editor's own.
    let motion = |s: &Session| {
        ide_tween::xfl::motion_object(ide_command::frame_ref_pub(&s.doc, &fp).unwrap()).unwrap()
    };
    s.motion_act(MotionAct::Easing(50.0)).unwrap();
    let m = motion(s);
    assert_eq!(m.time_maps[0].strength, 50.0);
    assert!(m.properties.iter().all(|p| p.time_map == Some(0)));
    s.motion_act(MotionAct::AddEase("Bounce".into())).unwrap();
    let k = m.properties.iter().position(|p| p.id == "Scale_X").unwrap();
    s.motion_act(MotionAct::EaseProperties(vec![k], Some(1)))
        .unwrap();
    let m = motion(s);
    assert_eq!((m.time_maps.len(), m.time_maps[1].strength), (2, 4.0));
    assert_eq!(m.property("Scale_X").unwrap().time_map, Some(1));
    let mut t = m.time_maps[1].clone();
    t.strength = 2.0;
    s.motion_act(MotionAct::SetEase(1, t)).unwrap();
    assert_eq!(motion(s).time_maps[1].strength, 2.0);
    s.motion_act(MotionAct::RemoveEase(1)).unwrap();
    let m = motion(s);
    assert_eq!(m.time_maps.len(), 1);
    assert_eq!(m.property("Scale_X").unwrap().time_map, None);
    assert_eq!(m.property("Scale_Y").unwrap().time_map, Some(0));
    // Orient to path: a rotation baked on every frame, then back to one key.
    s.motion_act(MotionAct::Orient(true)).unwrap();
    let m = motion(s);
    assert!(m.orient_to_path);
    assert_eq!(m.property("Rotation_Z").unwrap().keyframes.len(), 24);
    s.motion_act(MotionAct::Orient(false)).unwrap();
    assert_eq!(motion(s).property("Rotation_Z").unwrap().keyframes.len(), 1);
    // The path: bent by the Selection tool, a point moved by the Subselection tool.
    s.selection = vec![one];
    let mp = s.motion_path().expect("a path");
    assert_eq!(mp.segments.len(), 1);
    let seg = mp.segments[0];
    let mid = seg.eval(0.5);
    s.bend_motion_path(&seg, 0.5, (0.0, 40.0)).unwrap();
    let bent = s.motion_path().unwrap().segments[0];
    let now = bent.eval(0.5);
    assert!((now.1 - mid.1 - 40.0).abs() < 1e-3 && (now.0 - mid.0).abs() < 1e-3);
    s.set_motion_path(&[(
        23,
        ide_command::motion_path::Part::Anchor,
        (bent.points[3].0 + 10.0, bent.points[3].1),
    )])
    .unwrap();
    let moved = s.motion_path().unwrap().segments[0];
    assert!((moved.points[3].0 - bent.points[3].0 - 10.0).abs() < 1e-3);
    assert!((moved.points[2].0 - bent.points[2].0 - 10.0).abs() < 1e-3);
    // A path keyframe made roving: re-timed by its place along the path.
    let mid = s.motion_path().unwrap().motion.offset(5.0);
    s.set_motion_path(&[(
        5,
        ide_command::motion_path::Part::Anchor,
        (mid.0, mid.1 + 60.0),
    )])
    .unwrap();
    s.set_frame(5);
    s.selection = vec![one];
    s.motion_act(MotionAct::Roving(true)).unwrap();
    let m = motion(s);
    let k = &m.property("Motion_X").unwrap().keyframes[1];
    assert!(k.roving && (k.time - 5.0).abs() > 1e-3, "{k:?}");
    // Motion Path ▸ Switch keyframes to non-roving / roving: every inner keyframe.
    let roving = |s: &Session| -> Vec<bool> {
        motion(s)
            .property("Motion_X")
            .unwrap()
            .keyframes
            .iter()
            .map(|k| k.roving)
            .collect()
    };
    s.frame_sel = Some(session::FrameSel {
        layers: (0, 0),
        frames: (5, 6),
    });
    assert!(s.frame_action_enabled(FrameAction::Roving(false)));
    s.frame_action(FrameAction::Roving(false)).unwrap();
    assert!(roving(s).iter().all(|r| !r), "{:?}", roving(s));
    s.frame_action(FrameAction::Roving(true)).unwrap();
    let r = roving(s);
    assert!(
        !r[0] && !r[r.len() - 1] && r[1..r.len() - 1].iter().all(|x| *x),
        "{r:?}"
    );
    s.frame_sel = None;
    s.selection = vec![one];
    // Filters: added for the whole tween; a change at the playhead keyed there.
    s.set_frame(23);
    s.selection = vec![one];
    s.filters_op(ide_command::filters::Op::Add("BlurFilter".into()))
        .unwrap();
    s.selection = vec![one];
    s.filters_op(ide_command::filters::Op::Property(
        0,
        "blurX".into(),
        ide_command::filters::Value::Num(20.0),
    ))
    .unwrap();
    let m = motion(s);
    let bx = m.filter_property(0, "Blur_BlurX").unwrap();
    let keys: Vec<(f64, f64)> = bx.keyframes.iter().map(|k| (k.time, k.value)).collect();
    assert_eq!(keys, vec![(0.0, 5.0), (23.0, 20.0)]);
    assert_eq!(
        m.filter_property(0, "Blur_BlurY").unwrap().keyframes.len(),
        1
    );
    // Copy Motion, then Paste Motion back onto the same instance: the same motion.
    let before = ide_command::frame_ref_pub(&s.doc, &fp)
        .unwrap()
        .motion_object
        .clone();
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::CopyMotion).unwrap();
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::PasteMotion).unwrap();
    let after = ide_command::frame_ref_pub(&s.doc, &fp)
        .unwrap()
        .motion_object
        .clone();
    assert_eq!(before, after);
    // Remove Tween.
    s.select_frames((0, 0), (0, 1));
    s.frame_action(FrameAction::RemoveTween).unwrap();
    assert!(ide_command::motion::span_at(&s.doc, &tl, 0, 0).is_none());
    // A motion preset (made up here: 10 frames, 50 px right, fading in) on the
    // instance: a tween of its length, the instance starting transparent.
    let preset = ide_xfl::xml::parse(br#"<AnimationCore TimeScale="24000" Version="1" duration="10000"><TimeMap strength="0" type="Quadratic"/><metadata><names><name langID="en_US" value="t"/></names><Settings orientToPath="0" xformPtXOffsetPct="0.5" xformPtYOffsetPct="0.5" xformPtZOffsetPixels="0"/></metadata><PropertyContainer id="headContainer"><PropertyContainer id="Basic_Motion"><Property enabled="1" id="Motion_X" ignoreTimeMap="0" readonly="0" visible="1"><Keyframe anchor="0,0" next="0,0" previous="0,0" roving="0" timevalue="0"/><Keyframe anchor="0,50" next="0,50" previous="0,50" roving="0" timevalue="9000"/></Property><Property enabled="1" id="Motion_Y" ignoreTimeMap="0" readonly="0" visible="1"><Keyframe anchor="0,0" next="0,0" previous="0,0" roving="0" timevalue="0"/></Property></PropertyContainer><PropertyContainer id="Colors"><PropertyContainer id="Alpha_ColorXform"><Property enabled="1" id="Alpha_Amount" ignoreTimeMap="0" readonly="0" visible="1"><Keyframe anchor="0,0" next="0,0" previous="0,0" roving="0" timevalue="0"/><Keyframe anchor="0,100" next="0,100" previous="0,100" roving="0" timevalue="9000"/></Property></PropertyContainer></PropertyContainer><PropertyContainer id="Filters"/></PropertyContainer></AnimationCore>"#).unwrap();
    s.set_frame(0);
    s.selection = vec![one];
    s.apply_motion_preset(&preset, "Custom Presets/t", false)
        .unwrap();
    let (fp, _) = ide_command::motion::span_at(&s.doc, &tl, 0, 0).expect("a tween");
    let f = ide_command::frame_ref_pub(&s.doc, &fp).unwrap();
    assert_eq!(f.duration(), 10);
    let Some(ide_model::PageElement::SymbolInstance(i)) =
        f.elements.iter().flat_map(|l| l.iter()).next()
    else {
        panic!("an instance");
    };
    let a = i
        .color
        .as_ref()
        .and_then(|w| w.get())
        .and_then(|c| c.alpha_multiplier);
    assert_eq!(a, Some(0.0));
}

/// The Output panel keeps scripts' traces until a script clears it; errors go there too.
#[test]
fn output_panel() {
    let mut app = App::headless();
    app.run_script_now("a", "fl.trace('one');");
    app.run_script_now("b", "fl.outputPanel.trace('two');");
    assert_eq!(app.output.text, "one\ntwo\n");
    assert_eq!(app.bottom_tab, 1);
    app.run_script_now(
        "c",
        "fl.trace('x'); fl.outputPanel.clear(); fl.trace('three');",
    );
    assert_eq!(app.output.text, "three\n");
    app.run_script_now("d", "nope();");
    assert!(
        app.output
            .text
            .starts_with("three\nThe following JavaScript error(s) occurred:"),
        "{}",
        app.output.text
    );
    assert!(app.output.text.contains("nope"), "{}", app.output.text);
}

/// Scene panel and Transform panel edits: each one History step, undoable, and their
/// recorded JSFL replays to the same document.
#[test]
fn scene_and_transform_panels() {
    use ide_command::transform::Prop;
    use panels::Act;
    use session::SceneAction;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let s = app.session.as_mut().unwrap();
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    s.object_drawing = true;
    s.draw_shape("Oval", &ide_geom::ops::rect(4000, 0, 6000, 2000, 1, 1))
        .unwrap();
    let start = (*s.doc).clone();
    let skip = s.history.done().len();
    // Select the drawing object and rotate, scale and skew it in the Transform panel.
    s.selection = vec![ide_render::ElementRef {
        layer: 0,
        keyframe: 0,
        element: 1,
    }];
    for a in [
        Act::Transform(vec![(Prop::Rotation, 30.0)]),
        Act::Transform(vec![(Prop::ScaleX, 1.5), (Prop::ScaleY, 1.5)]),
        Act::DuplicateTransform(vec![(Prop::SkewX, 10.0)]),
        Act::Scene(SceneAction::Add),
        Act::Scene(SceneAction::Duplicate),
        Act::Scene(SceneAction::Rename(0, "Intro".into())),
        Act::Scene(SceneAction::Reorder(2, 0)),
    ] {
        app.status.clear();
        app.run(&ctx, Command::Panel(a));
        assert_eq!(app.status, "");
    }
    let s = app.session.as_mut().unwrap();
    assert_eq!(
        ide_command::scene::names(&s.doc),
        ["Scene 2 copy", "Intro", "Scene 2"]
    );
    assert_eq!(s.current_scene(), 0);
    // Undo the reorder: the scene shown follows.
    let before = ide_command::scene::Scenes::of(&s.doc);
    s.undo();
    assert_eq!(
        ide_command::scene::names(&s.doc),
        ["Intro", "Scene 2", "Scene 2 copy"]
    );
    assert_eq!(s.current_scene(), 2);
    s.redo();
    assert_eq!(ide_command::scene::Scenes::of(&s.doc), before);
    assert_eq!(s.current_scene(), 0);
    let steps = &s.history.done()[skip..];
    let (script, missing) = jsfl::script(steps);
    assert_eq!(missing, 0, "{script}");
    // Selecting isn't a step: select as the panel did.
    let script = format!(
        "var d = fl.getDocumentDOM(); d.selection = [d.getTimeline().layers[0].frames[0].elements[1]];\n{script}"
    );
    let out = ide_jsfl::run_with_documents(
        &script,
        Box::new(ide_jsfl::NoFiles),
        None,
        vec![("t".into(), start)],
    );
    assert_eq!(out.error, None, "{script}");
    let replayed = &out.documents[0].1;
    let scenes = |d: &ide_model::Document| {
        d.scenes()
            .map(|t| {
                let mut t = t.clone();
                for l in t.layers.iter_mut().flat_map(|l| l.iter_mut()) {
                    l.current = None;
                    l.is_selected = None;
                }
                ide_model::XmlNode::to_xml(&t)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(scenes(replayed), scenes(&s.doc), "{script}");
    assert_eq!(replayed.dom.current_timeline, s.doc.dom.current_timeline);
}

/// Window ▸ Tools closes and reopens the Tools panel in the dock, checked while shown;
/// Window ▸ Info shows its panel (in Essentials, from the icon column, as a flyout).
/// The Tools panel floated into a window docks again when its tab is dragged back.
#[test]
fn floating_tools_docks_back() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let run = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    run(&mut app, vec![]);
    run(&mut app, vec![]);
    let leaf_rect = |app: &App, main: bool| -> Option<(egui::Rect, bool)> {
        app.dock
            .as_ref()
            .unwrap()
            .iter_leaves()
            .find_map(|(path, l)| {
                (l.tabs.contains(&dock::Pane::Tools)
                    && (path.surface == egui_dock::SurfaceIndex::main()) == main)
                    .then_some((l.rect, l.tab_bar_hidden))
            })
    };
    let b = |p, pressed, ctrl: bool| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: if ctrl {
            egui::Modifiers::COMMAND
        } else {
            Default::default()
        },
    };
    let drag = |app: &mut App, from: egui::Pos2, to: egui::Pos2, ctrl: bool| {
        run(
            app,
            vec![egui::Event::PointerMoved(from), b(from, true, false)],
        );
        for k in 1..=12 {
            let p = from + (to - from) * (k as f32 / 12.0);
            run(app, vec![egui::Event::PointerMoved(p)]);
        }
        let m = if ctrl {
            egui::Modifiers::COMMAND
        } else {
            Default::default()
        };
        run(
            app,
            vec![egui::Event::ModifiersChanged(m), b(to, false, ctrl)],
        );
        run(app, vec![egui::Event::ModifiersChanged(Default::default())]);
        run(app, vec![]);
        run(app, vec![]);
    };
    // Pull it out by the grip along its top, onto the middle of the stage.
    let (docked, hidden) = leaf_rect(&app, true).expect("Tools docked");
    assert!(hidden);
    drag(
        &mut app,
        egui::pos2(docked.center().x + 6.0, docked.top() + 3.0),
        egui::pos2(660.0, 300.0),
        false,
    );
    let (win, hidden) = leaf_rect(&app, false).expect("Tools in a window");
    // Drag its tab (or the hidden bar's grip strip) onto the right part of the
    // Properties panel.
    let from = if hidden {
        egui::pos2(win.center().x, win.top() + 3.0)
    } else {
        win.left_top() + egui::vec2(25.0, 10.0)
    };
    let props = app
        .dock
        .as_ref()
        .unwrap()
        .iter_leaves()
        .find(|(_, l)| {
            l.tabs
                .iter()
                .any(|t| *t == dock::Pane::Panel("PROPERTIES".into()))
        })
        .map(|(_, l)| l.rect)
        .unwrap();
    let to = egui::pos2(props.right() - 15.0, props.center().y);
    drag(&mut app, from, to, false);
    assert!(
        leaf_rect(&app, true).is_some(),
        "Tools didn't dock: {:?}",
        leaf_rect(&app, false)
    );
    for _ in 0..3 {
        run(&mut app, vec![]);
    }
    // As it was: a narrow column without a tab bar.
    let (r, hidden) = leaf_rect(&app, true).unwrap();
    assert!(
        hidden && r.width() < 40.0,
        "docked back as {r:?}, tab bar hidden {hidden}"
    );
    // Dropped on the middle of the stage (which would make it the document's tab): its
    // own column beside the stage instead.
    drag(
        &mut app,
        egui::pos2(r.center().x + 6.0, r.top() + 3.0),
        egui::pos2(500.0, 300.0),
        false,
    );
    for _ in 0..3 {
        run(&mut app, vec![]);
    }
    // A narrow column: two columns of buttons here, where one wouldn't fit the height.
    let (r, hidden) = leaf_rect(&app, true).expect("Tools docked");
    assert!(
        hidden && r.width() < 100.0 && app.tools_cols_shown == 2,
        "dropped on the stage: {r:?}, tab bar hidden {hidden}, {} columns shown",
        app.tools_cols_shown
    );
    let alone = app
        .dock
        .as_ref()
        .unwrap()
        .iter_leaves()
        .all(|(_, l)| !l.tabs.contains(&dock::Pane::Tools) || l.tabs.len() == 1);
    assert!(alone);
}

/// In Classic: the Tools panel dropped beside the icon column keeps its width (both are
/// fixed-width columns); dropped above the Properties panel it's only as tall as its
/// tools; let go at the dock's left edge it's a full-height column there again.
#[test]
fn tools_docks_beside_icons_above_panels_and_at_the_edge() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let run = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    run(&mut app, vec![]);
    app.set_workspace(&ctx, "Classic", true);
    for _ in 0..3 {
        run(&mut app, vec![]);
    }
    let leaf = |app: &App, f: &dyn Fn(&dock::Pane) -> bool| -> egui::Rect {
        app.dock
            .as_ref()
            .unwrap()
            .iter_leaves()
            .find(|(path, l)| {
                path.surface == egui_dock::SurfaceIndex::main() && l.tabs.iter().any(f)
            })
            .map(|(_, l)| l.rect)
            .unwrap_or_else(|| {
                let all: Vec<_> = app
                    .dock
                    .as_ref()
                    .unwrap()
                    .iter_leaves()
                    .map(|(p, l)| (p.surface, l.tabs.clone(), l.rect))
                    .collect();
                panic!("no such leaf: {all:?}")
            })
    };
    let tools = |app: &App| leaf(app, &|t| *t == dock::Pane::Tools);
    let b = |p, pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let drag = |app: &mut App, from: egui::Pos2, to: egui::Pos2| {
        run(app, vec![egui::Event::PointerMoved(from), b(from, true)]);
        for k in 1..=12 {
            let p = from + (to - from) * (k as f32 / 12.0);
            run(app, vec![egui::Event::PointerMoved(p)]);
        }
        run(app, vec![b(to, false)]);
        for _ in 0..4 {
            run(app, vec![]);
        }
    };
    let home = tools(&app);
    assert!(
        home.left() < 5.0 && home.width() < 40.0,
        "Classic Tools {home:?}"
    );
    let full = home.height();
    let icons = leaf(&app, &|t| matches!(t, dock::Pane::Icons(_)));
    // Onto the left part of the icon column.
    drag(
        &mut app,
        egui::pos2(home.center().x + 6.0, home.top() + 3.0),
        egui::pos2(icons.left() + 4.0, icons.center().y),
    );
    let r = tools(&app);
    assert!(
        r.width() >= 30.0 && r.left() > 600.0,
        "beside the icon column: {r:?}"
    );
    // Onto the Properties panel's "above" drop button (over the middle one).
    let props = leaf(&app, &|t| *t == dock::Pane::Panel("PROPERTIES".into()));
    drag(
        &mut app,
        egui::pos2(r.center().x + 6.0, r.top() + 3.0),
        props.center() - egui::vec2(0.0, 85.0),
    );
    let r = tools(&app);
    assert!(
        r.width() > 100.0 && r.height() < props.height() * 0.45,
        "above Properties: {r:?} (Properties was {props:?}), tools {}",
        app.tools_height
    );
    // Back to the left edge: full height again.
    drag(
        &mut app,
        egui::pos2(r.center().x + 6.0, r.top() + 3.0),
        egui::pos2(2.0, 400.0),
    );
    let r = tools(&app);
    assert!(
        r.left() < 5.0 && r.width() < 40.0 && r.height() > full - 2.0,
        "at the left edge: {r:?}, was {home:?}"
    );
}

#[test]
fn every_tool_has_one_tools_panel_button() {
    use session::Tool as T;
    let all = [
        T::Selection,
        T::FreeTransform,
        T::Line,
        T::Rectangle,
        T::Oval,
        T::PaintBucket,
        T::InkBottle,
        T::Pencil,
        T::Brush,
        T::SprayBrush,
        T::Deco,
        T::Eraser,
        T::Pen,
        T::GradientTransform,
        T::Subselection,
        T::Hand,
        T::Zoom,
        T::Eyedropper,
        T::PolyStar,
        T::RectanglePrimitive,
        T::OvalPrimitive,
        T::AddAnchor,
        T::DeleteAnchor,
        T::ConvertAnchor,
        T::Lasso,
        T::Text,
        T::Bone,
        T::Bind,
        T::Rotation3D,
        T::Translation3D,
    ];
    let listed: Vec<T> = TOOL_SECTIONS
        .iter()
        .flat_map(|s| s.iter())
        .flat_map(|g| g.iter())
        .map(|e| e.tool)
        .collect();
    for t in all {
        assert_eq!(listed.iter().filter(|&&l| l == t).count(), 1, "{t:?}");
    }
    assert_eq!(listed.len(), all.len());
}

/// Presses `sc` as the platform sends it (Ctrl+X / C / V as clipboard events, as
/// egui-winit sends them) and returns what `App::keys` makes of it.
fn press(sc: &egui::KeyboardShortcut) -> Vec<Command> {
    let mut m = sc.modifiers;
    // On Linux the command key is Ctrl.
    m.ctrl |= m.command;
    let key = match (m.command, sc.logical_key) {
        (true, egui::Key::X) => egui::Event::Cut,
        (true, egui::Key::C) => egui::Event::Copy,
        (true, egui::Key::V) => egui::Event::Paste("x".into()),
        (_, k) => egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: m,
        },
    };
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        events: vec![egui::Event::ModifiersChanged(m), key],
        ..Default::default()
    };
    let app = App::headless();
    let mut got = Vec::new();
    let mut out = ctx.run_ui(raw, |ui| got = app.keys(ui));
    out.textures_delta.clear();
    got
}

#[test]
fn menu_shortcuts_are_the_keys() {
    // Every listed shortcut is a menu item, and pressing it gives that item's command.
    for (title, item, sc) in MENU_SHORTCUTS {
        // Edit Symbols is the Edit menu's run-time entry ("*": Edit Document in a symbol).
        let listed = MENUS
            .iter()
            .any(|(t, items)| t == title && items.contains(item))
            || (*title, *item) == ("Edit", "Edit Symbols");
        assert!(listed, "{title} ▸ {item} isn't in the menus");
        let want = App::menu_command(title, item)
            .unwrap_or_else(|| panic!("{title} ▸ {item} has no command"));
        assert_eq!(press(sc), vec![want], "{title} ▸ {item}");
    }
}

#[test]
fn text_shortcuts_are_the_keys() {
    for (sc, op) in properties::TEXT_SHORTCUTS {
        assert_eq!(press(sc), vec![Command::TextOp(*op)], "{op:?}");
    }
}

#[test]
fn tools_panel_toggles() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let frame = |app: &mut App| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    frame(&mut app);
    frame(&mut app);
    let has_tools = |app: &App| {
        app.dock
            .as_ref()
            .is_some_and(|d| matches!(dock::find(d, &dock::Pane::Tools), dock::Found::Tab(_)))
    };
    assert!(has_tools(&app));
    assert!(app.menu_checked("Window", "Tools"));
    app.run(&ctx, App::menu_command("Window", "Tools").unwrap());
    frame(&mut app);
    assert!(!has_tools(&app));
    assert!(!app.menu_checked("Window", "Tools"));
    app.run(&ctx, Command::ToggleTools);
    frame(&mut app);
    assert!(has_tools(&app));
    // Info lives in Essentials' icon column: it opens as a flyout.
    app.run(&ctx, App::menu_command("Window", "Info").unwrap());
    assert!(
        app.flyout
            .as_ref()
            .is_some_and(|f| f.group[f.shown] == dock::Pane::Panel("INFO".into()))
    );
    frame(&mut app);
    // A closed panel opens in a window of its own.
    app.run(
        &ctx,
        App::menu_command("Window", "Other Panels ▸ Scene").unwrap(),
    );
    assert!(app.dock.as_ref().unwrap().surfaces_count() > 1);
}

/// A script being typed isn't lost: closing the window asks to save it, Auto-Save and
/// Auto-Recovery see it, commands take it in, and the movie's shortcuts work from the editor.
#[test]
fn script_being_typed() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let pass = |app: &mut App, events: Vec<egui::Event>, close: bool| {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        if close {
            let v = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            v.events.push(egui::ViewportEvent::Close);
        }
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    pass(&mut app, vec![], false);
    app.run(&ctx, App::menu_command("Window", "Actions").unwrap());
    pass(&mut app, vec![], false);
    pass(&mut app, vec![], false);
    let focus = || ctx.memory_mut(|m| m.request_focus(egui::Id::new("actions editor")));
    focus();
    pass(&mut app, vec![], false);
    assert!(app.actions.typing(&ctx));
    pass(&mut app, vec![egui::Event::Text("stop();".into())], false);
    assert!(app.actions.dirty && app.actions.typing(&ctx));
    let script = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let l = s.timeline().unwrap().layers.iter().flat_map(|l| l.iter());
        l.flat_map(|l| l.frames.iter().flat_map(|f| f.iter()))
            .find_map(|f| f.script())
    };
    assert_eq!(script(&app), None);
    assert!(!app.session.as_ref().unwrap().dirty);
    // The window's close button.
    pass(&mut app, vec![], true);
    pass(&mut app, vec![], false);
    assert_eq!(script(&app).as_deref(), Some("stop();"));
    assert!(matches!(app.save_prompt, Some(Discard::Quit)));
    assert!(!app.quit_ok);
    app.answer_save_prompt(&ctx, save_prompt::Choice::Cancel);
    // Ctrl+Enter and Ctrl+S from the editor; its own keys stay its own.
    pass(&mut app, vec![], false);
    focus();
    pass(&mut app, vec![], false);
    assert!(app.actions.typing(&ctx));
    let commands = |key, modifiers| {
        let mut got = Vec::new();
        let input = egui::RawInput {
            events: vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                },
            ],
            ..Default::default()
        };
        let c = egui::Context::default();
        let mut out = c.run_ui(input, |ui| {
            let id = egui::Id::new("actions editor");
            let r = ui.interact(ui.max_rect(), id, egui::Sense::click());
            r.request_focus();
            got = app.keys(ui);
        });
        out.textures_delta.clear();
        got
    };
    let cmd = egui::Modifiers::COMMAND;
    assert_eq!(commands(egui::Key::Enter, cmd), [Command::TestMovie]);
    assert_eq!(commands(egui::Key::S, cmd), [Command::Save]);
    for (k, m) in [
        (egui::Key::Z, cmd),
        (egui::Key::A, cmd),
        (egui::Key::V, egui::Modifiers::NONE),
        (egui::Key::Delete, egui::Modifiers::NONE),
        (egui::Key::G, cmd),
        (egui::Key::D, cmd),
        // The panel's own: Check Syntax, Pin Script, Close Script.
        (egui::Key::T, cmd),
        (egui::Key::Equals, cmd),
        (egui::Key::Minus, cmd),
    ] {
        assert_eq!(commands(k, m), [], "{k:?}");
    }
    // The timeline's, the zoom's and the panels' too.
    use session::FrameAction as F;
    let (none, shift) = (egui::Modifiers::NONE, egui::Modifiers::SHIFT);
    for (k, m, a) in [
        (egui::Key::F5, none, F::InsertFrame),
        (egui::Key::F5, shift, F::RemoveFrames),
        (egui::Key::F6, none, F::InsertKeyframe),
        (egui::Key::F7, none, F::InsertBlankKeyframe),
    ] {
        assert_eq!(commands(k, m), [Command::Frames(a)], "{k:?}");
    }
    assert!(matches!(
        commands(egui::Key::Num2, cmd)[..],
        [Command::Magnify(_)]
    ));
    for k in [egui::Key::L, egui::Key::K] {
        assert!(
            matches!(commands(k, cmd)[..], [Command::TogglePanel(_)]),
            "{k:?}"
        );
    }
    // Any command takes the text in first.
    app.actions.text = "play();".into();
    app.actions.dirty = true;
    app.run(&ctx, Command::ZoomIn);
    assert_eq!(script(&app).as_deref(), Some("play();"));
    // Auto-Save counts it as a change.
    let dir = std::env::temp_dir().join(format!("splashcraft-typed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.fla");
    app.save_to(&f, false);
    app.session.as_mut().unwrap().enable_auto_save();
    app.save_to(&f, false);
    app.session.as_mut().unwrap().dirty = false;
    let mins = f64::from(app.session.as_ref().unwrap().doc.dom.auto_save_minutes());
    app.actions.text = "typed();".into();
    app.actions.dirty = true;
    app.auto_save(&ctx, 100.0);
    app.auto_save(&ctx, 100.0 + mins * 60.0);
    assert_eq!(script(&app).as_deref(), Some("typed();"));
    assert!(!app.session.as_ref().unwrap().dirty, "{}", app.status);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The Actions panel: F9 opens it on the current keyframe; an edit becomes the
/// frame's script (one History step) when the panel lets go of it.
#[test]
fn actions_panel() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let pass = |app: &mut App| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    pass(&mut app);
    app.run(&ctx, App::menu_command("Window", "Actions").unwrap());
    pass(&mut app);
    pass(&mut app);
    assert!(app.pane_showing(&dock::Pane::Panel("ACTIONS".into())));
    // Window ▸ Actions hides a showing panel and shows it again.
    app.run(&ctx, Command::TogglePanel(16));
    pass(&mut app);
    assert!(!app.pane_showing(&dock::Pane::Panel("ACTIONS".into())));
    app.run(&ctx, Command::TogglePanel(16));
    pass(&mut app);
    pass(&mut app);
    assert!(app.pane_showing(&dock::Pane::Panel("ACTIONS".into())));
    // In its own window, its tab can be closed.
    assert!(
        app.window_tabs
            .contains(&dock::Pane::Panel("ACTIONS".into()))
    );
    app.actions.text = "stop();".into();
    app.actions.dirty = true;
    app.run(&ctx, App::menu_command("Window", "Actions").unwrap());
    pass(&mut app);
    let script = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let l = s
            .timeline()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap();
        l.frames.as_ref().unwrap().iter().next().unwrap().script()
    };
    assert_eq!(script(&app).as_deref(), Some("stop();"));
    app.run(&ctx, Command::Undo);
    assert_eq!(script(&app), None);
    // Lines are written with the platform's ending, as legacy 5.5 saves them; a script keeps the
    // ending it had.
    let mac = app.session.as_ref().unwrap().doc.dom.platform.as_deref() == Some("Macintosh");
    let nl = if mac { "\r" } else { "\r\n" };
    app.run(&ctx, App::menu_command("Window", "Actions").unwrap());
    pass(&mut app);
    pass(&mut app);
    app.actions.text = "a();\nb();".into();
    app.actions.dirty = true;
    app.run(&ctx, App::menu_command("Window", "Actions").unwrap());
    pass(&mut app);
    assert_eq!(script(&app), Some(format!("a();{nl}b();")));
    app.run(&ctx, App::menu_command("Window", "Actions").unwrap());
    pass(&mut app);
    pass(&mut app);
    assert_eq!(app.actions.text, "a();\nb();");
    app.actions.text = "a();\nb();\nc();".into();
    app.actions.dirty = true;
    app.run(&ctx, App::menu_command("Window", "Actions").unwrap());
    pass(&mut app);
    assert_eq!(script(&app), Some(format!("a();{nl}b();{nl}c();")));
}

/// The Library through the app: Insert ▸ New Symbol (its dialog, then editing the
/// symbol), duplicate, rename, folders, properties, delete, and a symbol dropped onto
/// the stage.
#[test]
fn library_editing() {
    use session::LibraryAction as L;
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.run(&ctx, Command::NewSymbol);
    let d = app.convert_dialog.clone().expect("dialog");
    assert!(d.new_symbol);
    assert_eq!(d.name, "Symbol 1");
    let s = app.session.as_mut().unwrap();
    s.new_symbol("Ball", ide_command::symbol::Kind::Graphic)
        .unwrap();
    assert_eq!(
        s.current().timeline,
        ide_render::TimelineRef::Symbol("Ball".into())
    );
    s.draw_shape("Oval", &ide_geom::ops::rect(-200, -200, 200, 200, 1, 1))
        .unwrap();
    s.exit_to(0);
    app.run(&ctx, Command::Library(L::Duplicate("Ball".into())));
    app.run(&ctx, Command::Library(L::NewFolder));
    app.run(
        &ctx,
        Command::Library(L::MoveToFolder(
            "untitled folder 1".into(),
            vec!["Ball copy".into()],
            false,
        )),
    );
    app.run(
        &ctx,
        Command::Library(L::Rename(
            "untitled folder 1/Ball copy".into(),
            "Spare".into(),
        )),
    );
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.symbol_names(), ["Ball", "untitled folder 1/Spare"]);
    // Dropped on the stage: an instance centred there.
    s.add_to_stage("Ball", (100.0, 50.0)).unwrap();
    let (_, m) = s.selected_matrix().unwrap();
    assert_eq!(m, [1.0, 0.0, 0.0, 1.0, 100.0, 50.0]);
    app.run(&ctx, Command::SymbolProperties("Ball".into()));
    assert_eq!(
        app.props_dialog.as_ref().unwrap().kind,
        ide_command::symbol::Kind::Graphic
    );
    app.props_dialog = None;
    // Deleting it takes its instance off the stage too.
    app.run(&ctx, Command::Library(L::Delete("Ball".into())));
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.symbol_names(), ["untitled folder 1/Spare"]);
    let n = s
        .timeline()
        .unwrap()
        .layers
        .as_ref()
        .unwrap()
        .iter()
        .next()
        .unwrap()
        .frames
        .as_ref()
        .unwrap()
        .iter()
        .next()
        .unwrap()
        .elements
        .as_ref()
        .map_or(0, |l| l.items.len());
    assert_eq!(n, 0);
    app.run(&ctx, Command::Undo);
    assert_eq!(app.session.as_ref().unwrap().symbol_names().len(), 2);
}

/// Ruler guides: kept in the timeline's `guides` attribute as legacy 5.5 writes it, no History
/// step, and points snap to them.
#[test]
fn guides() {
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.run(&ctx, Command::ToggleView(ViewToggle::Rulers));
    let s = app.session.as_mut().unwrap();
    s.set_guides(vec![
        ide_model::Guide {
            vertical: false,
            at: 172.0,
        },
        ide_model::Guide {
            vertical: true,
            at: 151.0,
        },
    ]);
    assert!(s.history.done().is_empty());
    assert!(ide_command::ViewSettings::of(&s.doc).rulers);
    s.zoom = 1.0;
    assert_eq!(
        s.snapper(&[]).snap((158.0, 30.0), s.snap_reach()),
        (151.0, 30.0)
    );
    let x = s.doc.save();
    let xml = String::from_utf8_lossy(x.get("DOMDocument.xml").unwrap()).into_owned();
    assert!(
            xml.contains(r#"guides='&lt;guidelines&gt;&lt;guideline direction="h"&gt;172&lt;/guideline&gt;&lt;guideline direction="v"&gt;151&lt;/guideline&gt;&lt;/guidelines&gt;'"#),
            "{xml}"
        );
    assert!(xml.contains(r#"rulerVisible="true""#));
    app.run(&ctx, Command::ClearGuides);
    let s = app.session.as_ref().unwrap();
    assert!(s.timeline().unwrap().guides.is_none());
}

/// A document that can't be opened (corrupt, of an unknown kind, missing): legacy 5.5's alert with
/// its path, and it leaves Open Recent.
#[test]
fn failed_open_alerts_as_legacy() {
    let dir = std::env::temp_dir().join(format!("splashcraft-alerts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("corrupt.fla"), [7u8; 300]).unwrap();
    std::fs::write(dir.join("data.xyz"), b"zz").unwrap();
    let mut app = App::headless();
    for name in ["corrupt.fla", "data.xyz", "gone.fla"] {
        let p = dir.join(name);
        app.recents.add_file(&p);
        app.class_alert = None;
        app.open_path(&p);
        assert!(app.session.is_none(), "{name}");
        assert_eq!(
            app.class_alert,
            Some((format!("Failed to open document.{}.", p.display()), false)),
            "{name}"
        );
        let abs = std::path::absolute(&p).unwrap();
        assert!(!app.recents.files.contains(&abs), "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// File ▸ Open of a script or text file (legacy 5.5 opens `notes.txt` as a script document, no
/// alert): the script editor at the next frame.
#[test]
fn open_script_files_as_legacy() {
    let dir = std::env::temp_dir().join(format!("splashcraft-openscript-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::headless();
    app.prefs.builtin_scripts = true;
    let ctx = egui::Context::default();
    for name in ["notes.txt", "a.as", "b.jsfl"] {
        let p = dir.join(name);
        std::fs::write(&p, b"// hi\n").unwrap();
        app.class_alert = None;
        app.open_path(&p);
        assert_eq!(app.class_alert, None, "{name}");
        app.files_scripts_frame(&ctx);
        assert!(app.scripts.is_open(&p), "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Document Settings' sizes out of 1 to 2880 px: legacy 5.5's alert, in the ruler units.
#[test]
fn document_size_alert_as_legacy() {
    use new_document::size_alert;
    assert_eq!(size_alert(550.0, 5), None);
    assert_eq!(size_alert(2880.0, 5), None);
    assert_eq!(
        size_alert(9999.0, 5).as_deref(),
        Some("Please enter a number between 1.00 and 2880.00 px.")
    );
    assert_eq!(
        size_alert(0.0, 5).as_deref(),
        Some("Please enter a number between 1.00 and 2880.00 px.")
    );
    assert_eq!(
        size_alert(0.5, 2).as_deref(),
        Some("Please enter a number between 1.00 and 2880.00 pt.")
    );
}

/// File ▸ Publish Settings: OK changes the document's settings without a History step;
/// Publish in the dialog keeps them (here a new SWF name) and publishes; Cancel changes
/// nothing.
/// Go to Source shows the very script each error is in: of two layers of one name, under a
/// hidden layer that isn't published, in a symbol, on a button in a group; a class file in the
/// script editor, at its line. Check Syntax's too.
#[test]
fn go_to_source_finds_each_script() {
    let dir = std::env::temp_dir().join(format!("splashcraft-sources-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("CBad.as"), "class CBad {\n  var a:Number = ;\n}\n").unwrap();
    std::fs::write(dir.join("inc3.as"), "var i:int = 1;\nvar j:int = ;\n").unwrap();
    let uri = |n: &str| ide_jsfl::publishing::path_to_uri(&dir.join(n).to_string_lossy());
    let script = format!(
        r#"
        function scripted(d, as3, name) {{
            var tl = d.getTimeline();
            tl.layers[0].name = "a";
            tl.addNewLayer("a"); tl.addNewLayer("hidden");
            tl.layers[0].visible = false;
            tl.layers[0].frames[0].actionScript = "var h = ;";
            tl.layers[1].frames[0].actionScript = as3 ? "var up = ; // upper" : "var c:CBad = new CBad();";
            tl.layers[2].frames[0].actionScript = "stop();\nvar low = ;";
            d.library.addNewItem("movie clip", "MC");
            d.library.editItem("MC");
            d.getTimeline().layers[0].frames[0].actionScript = "var s = 1;\n\nvar mc = ;";
            d.exitEditMode();
            d.getTimeline().currentLayer = 2;
            d.library.addItemToDocument({{x: 50, y: 50}}, "MC");
            var xml = d.exportPublishProfileString();
            d.importPublishProfileString(xml.replace(/<InvisibleLayer>1/, "<InvisibleLayer>0"));
        }}
        var d = fl.createDocument("timeline");
        d.asVersion = 2;
        scripted(d, false);
        d.library.addNewItem("button", "Btn");
        d.library.editItem("Btn");
        d.addNewRectangle({{left: 0, top: 0, right: 20, bottom: 20}}, 0);
        d.exitEditMode();
        d.getTimeline().currentLayer = 2;
        d.selectNone();
        d.library.addItemToDocument({{x: 90, y: 50}}, "Btn");
        d.selection[0].actionScript = "on (release) {{\n  var b = ;\n}}";
        d.group();
        fl.saveDocument(d, "{}");
        d = fl.createDocument("timeline");
        d.asVersion = 3;
        scripted(d, true);
        d.getTimeline().layers[2].frames[0].actionScript += "\ninclude \"inc3.as\"";
        fl.saveDocument(d, "{}");
        "#,
        uri("two.fla"),
        uri("three.fla"),
    );
    let out = ide_jsfl::run(&script, Box::new(ide_jsfl::LocalFiles));
    assert!(out.error.is_none(), "{:?}", out.error);

    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.prefs.builtin_scripts = true;
    let file = |n: &str| dir.join(n).to_string_lossy().into_owned();
    for (fla, as3, want) in [
        (
            "two.fla",
            false,
            vec![
                (
                    "Scene=Scene 1, layer=a, frame=1, Line 2".into(),
                    "var low",
                    2,
                ),
                (
                    "Scene=Scene 1, layer=a, frame=1, Line 2".into(),
                    "on (release)",
                    2,
                ),
                (
                    "Symbol=MC, layer=Layer 1, frame=1, Line 3".into(),
                    "var mc",
                    3,
                ),
                (format!("{}, Line 2", file("CBad.as")), "", 2),
            ],
        ),
        (
            "three.fla",
            true,
            vec![
                ("Scene 1, Layer 'a', Frame 1, Line 1".into(), "var up", 1),
                ("Scene 1, Layer 'a', Frame 1, Line 2".into(), "var low", 2),
                (
                    "Symbol 'MC', Layer 'Layer 1', Frame 1, Line 3".into(),
                    "var mc",
                    3,
                ),
                (format!("{}, Line 2", file("inc3.as")), "", 2),
            ],
        ),
    ] {
        app.open_path(&dir.join(fla));
        app.run(&ctx, Command::Publish);
        let rows = app.compiler_errors.entries().to_vec();
        let mut places: Vec<_> = rows.iter().map(|r| r.location.clone()).collect();
        places.dedup();
        let mut expected: Vec<String> = want.iter().map(|w| w.0.clone()).collect();
        expected.dedup();
        assert_eq!(places, expected, "{fla}");
        for (location, text, line) in want {
            let row = (rows.iter())
                .filter(|r| r.location == location)
                .find(|r| {
                    // (Two scripts can be in one place: the button's has its path.)
                    let button = matches!(r.source, Some(ide_publish::Source::Instance(_)));
                    button == text.starts_with("on")
                })
                .unwrap_or_else(|| panic!("{location} {text}"));
            assert_eq!(row.line, Some(line));
            let source = row.source.clone().expect(&location);
            app.run(
                &ctx,
                Command::CompilerErrors(output::ErrorsAct::GoTo(source.clone(), row.line)),
            );
            if let ide_publish::Source::File(p) = &source {
                assert!(app.scripts.is_open(std::path::Path::new(p)));
                continue;
            }
            let s = app.session.as_ref().unwrap();
            let shown = actions::script_shown(s, as3);
            assert!(shown.contains(text), "{location}: {shown}");
            // Check Syntax names the place as publishing does.
            let checked = ide_publish::check_script(&s.doc, &source, &shown);
            assert_eq!(checked[0].location, location);
            assert_eq!(checked[0].source, Some(source));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_movie_without_a_gpu_says_so() {
    // Headless there is no wgpu device: the command reports it rather than failing.
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.run(
        &ctx,
        App::menu_command("Control", "Test Movie ▸ Test").unwrap(),
    );
    assert!(app.test_movie.is_none());
    assert!(app.status.contains("GPU"), "{}", app.status);
}

#[test]
fn publish_settings_dialog_applies() {
    use ide_command::publish_settings as ps;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    app.run(
        &ctx,
        App::menu_command("File", "Publish Settings…").unwrap(),
    );
    assert!(app.publish_settings.is_some());
    app.publish_settings_done(&ctx, publish_settings::Outcome::Cancel);
    assert!(app.publish_settings.is_none());
    assert!(!app.session.as_ref().unwrap().dirty);

    let mut x = app
        .session
        .as_ref()
        .unwrap()
        .doc
        .publish_settings
        .clone()
        .unwrap();
    ps::set_player(&mut x, 3);
    app.publish_settings_done(&ctx, publish_settings::Outcome::Ok(x));
    let s = app.session.as_ref().unwrap();
    assert!(s.dirty);
    assert_eq!(s.history.done().len(), 0);
    let settings = ide_publish::Settings::of(&s.doc);
    assert_eq!((settings.version, settings.as_version), (8, 2));

    let dir = std::env::temp_dir().join(format!("splashcraft-ps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    app.save_to(&dir.join("doc.fla"), true);
    let mut x = app
        .session
        .as_ref()
        .unwrap()
        .doc
        .publish_settings
        .clone()
        .unwrap();
    ps::set_file_name(&mut x, &ps::FORMATS[0], "movie.swf");
    app.run(&ctx, Command::PublishSettings);
    app.publish_settings_done(&ctx, publish_settings::Outcome::Publish(x));
    assert!(
        app.publish_settings.is_some(),
        "Publish keeps the dialog open"
    );
    let swf = std::fs::read(dir.join("movie.swf")).expect("published under the new name");
    assert_eq!(swf[3], 8, "SWF version 8");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Properties ▸ Document as legacy 5.5 has it: Publish and Export Movie add to SWF HISTORY without
/// a History step, Log writes the table to Output, Clear empties it; FPS edited in place is one
/// "Modify FLA Document" step; an AS3 class typed with no definition is kept, with the warning; the
/// pencil makes its file.
#[test]
fn document_properties_and_swf_history() {
    use ide_command::swf_history as hist;
    let ctx = egui::Context::default();
    let mut app = App::headless();
    app.run(&ctx, Command::New);
    let dir = std::env::temp_dir().join(format!("splashcraft-hist-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    app.save_to(&dir.join("doc.fla"), true);
    app.run(&ctx, Command::Publish);
    let swf = std::fs::read(dir.join("doc.swf")).expect("published");
    let s = app.session.as_ref().unwrap();
    let list = hist::entries(&s.doc);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].size, swf.len() as u64);
    assert!(s.dirty);
    assert!(s.history.done().is_empty(), "not a History step");

    app.begin_export(
        export_ui::Kind::Movie,
        ("SWF Movie", "swf"),
        &dir.join("e.swf"),
    );
    assert_eq!(hist::entries(&app.session.as_ref().unwrap().doc).len(), 2);
    // Kept when saved.
    app.save_to(&dir.join("doc.fla"), true);
    let back = ide_model::Document::load(
        &ide_xfl::XflFiles::from_zip(&std::fs::read(dir.join("doc.fla")).unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(hist::entries(&back).len(), 2);

    app.output.text.clear();
    app.run(&ctx, Command::SwfLog);
    assert!(app.output.text.starts_with("SWF History Log\n"));
    assert_eq!(app.output.text.lines().count(), 8);

    let s = app.session.as_mut().unwrap();
    let mut v = ide_command::DocumentSettings::of(&s.doc.dom);
    v.frame_rate = 30.0;
    s.modify_document(v).unwrap();
    assert_eq!(s.history.done().len(), 1);
    assert_eq!(s.history.done()[0].label, "Modify FLA Document");
    assert_eq!(s.doc.dom.frame_rate(), 30.0);
    s.clear_swf_history();
    assert!(hist::entries(&s.doc).is_empty());
    assert_eq!(s.history.done().len(), 1);

    app.run(&ctx, Command::SetDocumentClass("NoSuchClass".into()));
    assert_eq!(app.asked(), Some(prefs::WARN_CLASS));
    app.warn_ask = None;
    let x = app
        .session
        .as_ref()
        .unwrap()
        .doc
        .publish_settings
        .clone()
        .unwrap();
    assert_eq!(
        ide_command::publish_settings::get_or(
            &x,
            ide_command::publish_settings::SWF,
            "DocumentClass",
            ""
        ),
        "NoSuchClass"
    );
    app.run(&ctx, Command::EditDocumentClass);
    assert_eq!(
        app.open.as_ref().and_then(|o| o.save.clone()).as_deref(),
        Some("NoSuchClass.as"),
        "a new class file, from the template"
    );
    app.open = None;
    // No class: the Create ActionScript 3.0 Class dialog.
    app.run(&ctx, Command::SetDocumentClass(String::new()));
    app.run(&ctx, Command::EditDocumentClass);
    assert_eq!(app.create_class.as_deref(), Some(""));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn bones_in_a_shape() {
    let dom = br##"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="550" height="400">
     <timelines><DOMTimeline name="Scene 1"><layers>
       <DOMLayer name="Layer 1" color="#4FFF4F" current="true" isSelected="true"><frames><DOMFrame index="0" duration="20" keyMode="9728"><elements>
         <DOMShape><fills><FillStyle index="1"><SolidColor color="#FF0000"/></FillStyle></fills>
         <strokes><StrokeStyle index="1"><SolidStroke scaleMode="normal" weight="2"><fill><SolidColor/></fill></SolidStroke></StrokeStyle></strokes>
         <edges><Edge fillStyle1="1" strokeStyle="1" edges="!6000 3000|6000 5000!6000 5000|2000 5000!2000 5000|2000 3000!2000 3000|6000 3000"/></edges></DOMShape>
       </elements></DOMFrame></frames></DOMLayer>
     </layers></DOMTimeline></timelines>
</DOMDocument>"##;
    let files = ide_xfl::XflFiles::from_files(vec![("DOMDocument.xml".to_owned(), dom.to_vec())]);
    let doc = ide_model::Document::load(&files).unwrap();
    let mut s = Session::new("rect.fla".into(), doc, None);
    let er = |layer, keyframe, element| ide_render::ElementRef {
        layer,
        keyframe,
        element,
    };
    assert!(s.is_plain_shape(er(0, 0, 0)));
    // Outside the shape: refused, nothing changes.
    assert!(
        s.add_shape_bone(er(0, 0, 0), None, (120.0, 200.0), (330.0, 200.0))
            .is_err()
    );
    s.add_shape_bone(er(0, 0, 0), None, (120.0, 200.0), (200.0, 200.0))
        .unwrap();
    assert!(s.is_shape_armature(er(0, 0, 0)) && !s.is_plain_shape(er(0, 0, 0)));
    s.add_shape_bone(
        er(0, 0, 0),
        Some("ikNode_3"),
        (200.0, 200.0),
        (270.0, 160.0),
    )
    .unwrap();
    let layer = |s: &Session, i: usize| {
        s.timeline()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .nth(i)
            .unwrap()
            .clone()
    };
    let arm = layer(&s, 0);
    assert_eq!(arm.name.as_deref(), Some("Armature_2"));
    let f = arm.frames.as_ref().unwrap().iter().next().unwrap().clone();
    assert_eq!(f.duration(), 1);
    let j = ide_command::ik::joints(&f, 0);
    let at: Vec<_> = j
        .iter()
        .map(|j| {
            (
                (j.at.0 * 20.0).round() / 20.0,
                (j.at.1 * 20.0).round() / 20.0,
            )
        })
        .collect();
    assert_eq!(at, vec![(120.0, 200.0), (200.0, 200.0), (270.0, 160.0)]);
    assert!(
        s.doc
            .symbols
            .values()
            .any(|x| x.item.name.as_deref() == Some("lsd_1")
                && x.item.symbol_type.as_deref() == Some("ik container"))
    );
    // Layer 1 keeps an empty keyframe.
    let l1 = layer(&s, 1);
    assert!(
        l1.frames
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .elements
            .as_ref()
            .unwrap()
            .items
            .is_empty()
    );
    // Saved and loaded again, the armature is the same.
    let again = ide_model::Document::load(&s.doc.save()).unwrap();
    let s2 = Session::new("rect.fla".into(), again, None);
    assert_eq!(
        layer(&s2, 0)
            .frames
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .extra,
        f.extra
    );
    // Moved (the IK Shape panel's X, a drag, the arrow keys): the joints go with it.
    s.selection = vec![er(0, 0, 0)];
    s.move_selection(20.0, 0.0);
    let f = layer(&s, 0)
        .frames
        .as_ref()
        .unwrap()
        .iter()
        .next()
        .unwrap()
        .clone();
    let at: Vec<_> = ide_command::ik::joints(&f, 0)
        .iter()
        .map(|j| {
            (
                (j.at.0 * 20.0).round() / 20.0,
                (j.at.1 * 20.0).round() / 20.0,
            )
        })
        .collect();
    assert_eq!(at, vec![(140.0, 200.0), (220.0, 200.0), (290.0, 160.0)]);
    s.undo();
    // Undo twice more: the plain shape again.
    s.undo();
    s.undo();
    assert!(s.is_plain_shape(er(0, 0, 0)));
}

/// Publishing (and the other commands that write or play the movie) just after the start,
/// while the fonts are still being read, waits for them: on a slow computer the movie was
/// published with its text left out.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn publish_waits_for_the_fonts() {
    let ctx = egui::Context::default();
    let late = || {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let mut db = ide_render::fonts::FontDb::new();
            let own = egui::FontDefinitions::default();
            db.add(own.font_data["Ubuntu-Light"].font.to_vec());
            let _ = tx.send(db);
        });
        rx
    };
    for c in [Command::Publish, Command::TestMovie] {
        let mut app = App::headless();
        app.fonts_rx = Some(late());
        app.run_command(&ctx, c);
        assert_eq!(app.fonts.as_ref().map(|f| f.len()), Some(1));
        assert!(app.fonts_rx.is_none());
    }
    // A command that doesn't need them doesn't wait.
    let mut app = App::headless();
    app.fonts_rx = Some(late());
    app.run_command(&ctx, Command::FontMapping);
    assert!(app.fonts.is_none());
}
