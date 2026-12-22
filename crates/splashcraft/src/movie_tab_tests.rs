//! Test Movie in a tab and in a window: whose the keys are. (Skipped without a GPU.)
use super::*;
use eframe::egui_wgpu::{RenderState, Renderer, RendererOptions, SurfaceConfig};
use egui::{Event, Key, Modifiers};
use ide_player::wgpu;

fn render_state() -> Option<RenderState> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).ok()?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = Renderer::new(&device, format, RendererOptions::default());
    Some(RenderState {
        available_adapters: vec![adapter.clone()],
        adapter,
        instance,
        device,
        queue,
        target_format: format,
        renderer: std::sync::Arc::new(egui::mutex::RwLock::new(renderer)),
        surface_config: SurfaceConfig::LOW_LATENCY,
    })
}

fn key(key: Key, modifiers: Modifiers) -> Vec<Event> {
    [true, false]
        .map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .to_vec()
}

/// `f` on a stack as the program's main thread has it.
fn big_stack(f: fn()) {
    let t = std::thread::Builder::new().stack_size(16 << 20);
    if let Err(e) = t.spawn(f).unwrap().join() {
        std::panic::resume_unwind(e);
    }
}

struct Ui {
    ctx: egui::Context,
    app: App,
}

impl Ui {
    /// A document with a selected rectangle, and a movie that traces the keys it gets.
    fn new(in_tab: bool) -> Option<Ui> {
        let rs = render_state()?;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = App::headless();
        app.run(&ctx, Command::New);
        let s = app.session.as_mut().unwrap();
        s.run_jsfl(
            "var d = fl.getDocumentDOM(); d.addNewRectangle({left:10,top:10,right:60,bottom:60}, 0);
             d.getTimeline().layers[0].frames[0].actionScript =
               \"stage.addEventListener('keyDown', function(e) { trace('key', e.keyCode); });\";
             d.selectAll();",
        )
        .unwrap();
        let options = ide_publish::Options::default();
        let p = ide_publish::publish(std::sync::Arc::new(s.doc.as_ref().clone()), &options);
        assert!(p.messages.is_empty(), "{:?}", p.messages);
        app.wgpu = Some(rs.clone());
        let mut u = Ui { ctx, app };
        for _ in 0..3 {
            u.frame(vec![], Modifiers::NONE);
        }
        let ctx = u.ctx.clone();
        u.app.play_swf(&ctx, &rs, "t.swf", None, &p.swf, None);
        u.app.test_movie.as_mut().unwrap().in_tab = in_tab;
        u.app.movie_tab = in_tab;
        for _ in 0..4 {
            u.frame(vec![], Modifiers::NONE);
        }
        Some(u)
    }

    fn frame(&mut self, mut events: Vec<Event>, modifiers: Modifiers) {
        events.insert(0, Event::ModifiersChanged(modifiers));
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600.0, 1200.0),
            )),
            focused: true,
            events,
            ..Default::default()
        };
        let mut out = self.ctx.run_ui(input, |ui| self.app.draw(ui));
        out.textures_delta.clear();
    }

    fn press(&mut self, k: Key, m: Modifiers) {
        self.frame(key(k, m), m);
        for _ in 0..2 {
            self.frame(vec![], Modifiers::NONE);
        }
    }
}

#[test]
fn a_movie_tabs_keys_leave_the_document_alone() {
    big_stack(a_movie_tabs_keys_leave_the_document_alone_);
}

fn a_movie_tabs_keys_leave_the_document_alone_() {
    let Some(mut u) = Ui::new(true) else { return };
    let before = u.app.session.as_ref().unwrap().history.done().len();
    for (k, m) in [
        (Key::Delete, Modifiers::NONE),
        (Key::ArrowLeft, Modifiers::NONE),
        (Key::Tab, Modifiers::NONE),
        (Key::Z, Modifiers::COMMAND),
        (Key::F8, Modifiers::NONE),
        (Key::F6, Modifiers::NONE),
        (Key::D, Modifiers::COMMAND),
    ] {
        u.press(k, m);
    }
    assert_eq!(u.app.session.as_ref().unwrap().history.done().len(), before);
    assert!(!modal::is_open(&u.ctx));
    let said = u.app.output.text.clone();
    for code in ["key 46", "key 37", "key 9"] {
        assert!(said.contains(code), "{code}: {said}");
    }
    // The file's keys work; the tab's Close closes the movie, not the document.
    u.press(Key::N, Modifiers::COMMAND);
    assert!(modal::is_open(&u.ctx), "New");
    u.press(Key::Escape, Modifiers::NONE);
    assert!(!modal::is_open(&u.ctx));
    u.press(Key::W, Modifiers::COMMAND);
    assert!(u.app.test_movie.is_none() && u.app.session.is_some());
    // And the document has its keys again.
    u.press(Key::A, Modifiers::COMMAND);
    u.press(Key::Delete, Modifiers::NONE);
    assert!(u.app.session.as_ref().unwrap().history.done().len() > before);
}

#[test]
fn a_document_comes_in_front_of_the_movie() {
    big_stack(a_document_comes_in_front_of_the_movie_);
}

fn a_document_comes_in_front_of_the_movie_() {
    let Some(mut u) = Ui::new(true) else { return };
    let ctx = u.ctx.clone();
    u.app.run(&ctx, Command::New);
    assert!(!u.app.movie_tab && u.app.test_movie.is_some());
}

/// Test Movie's window: Tab and Space are the movie's, not its menu bar's.
#[test]
fn a_movie_windows_keys_are_the_movies() {
    big_stack(a_movie_windows_keys_are_the_movies_);
}

fn a_movie_windows_keys_are_the_movies_() {
    let Some(mut u) = Ui::new(false) else { return };
    for k in [Key::Tab, Key::Space, Key::Tab, Key::Space] {
        u.press(k, Modifiers::NONE);
    }
    let said = u.app.output.text.clone();
    assert_eq!(said.matches("key 9").count(), 2, "{said}");
    assert_eq!(said.matches("key 32").count(), 2, "{said}");
}
