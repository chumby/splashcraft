//! [`crate::MoviePlayer`]: scripts without an end, and an input method's text. (Skipped without
//! a GPU.)

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::{Gpu, MoviePlayer, TestPlayer, wgpu};

fn gpu() -> Option<Gpu> {
    let b = ruffle_render_wgpu::backend::WgpuRenderBackend::for_offscreen(
        (8, 8),
        wgpu::Backends::PRIMARY,
        wgpu::PowerPreference::LowPower,
    )
    .ok()?;
    let d = b.descriptors();
    Some(Gpu {
        instance: d.wgpu_instance.clone(),
        adapter: d.adapter.clone(),
        device: d.device.clone(),
        queue: d.queue.clone(),
    })
}

/// A movie whose first frame has `script`.
fn movie(script: &str, as3: bool, limit: &str) -> Option<MoviePlayer> {
    use ide_command::frames::{Op, apply};
    use ide_command::publish_settings as ps;
    let gpu = gpu()?;
    let mut doc = ide_model::Document::new_blank("t");
    let mut x = ps::new_document("t");
    let version = if as3 { "3" } else { "2" };
    ps::set(&mut x, ps::SWF, "ActionScriptVersion", version);
    ps::set(&mut x, ps::SWF, "ScriptStuckDelay", limit);
    doc.publish_settings = Some(x);
    let scene = ide_model::TimelineRef::Scene(0);
    let op = Op::Script(0, Some(script.into()));
    let c = apply(&doc, &scene, &[0], &op, 1).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    let p = ide_publish::publish(Arc::new(doc), &ide_publish::Options::default());
    assert!(p.messages.is_empty(), "{:?}", p.messages);
    Some(MoviePlayer::new(&gpu, &p.swf, "t.swf", None, None, (64, 64), 1.0).unwrap())
}

/// A frame of the window, and how long it took.
fn frame(p: &mut MoviePlayer) -> Duration {
    let t = Instant::now();
    p.resize(64, 64, 1.0);
    p.tick(0.05);
    p.render();
    t.elapsed()
}

/// Frames until what the movie wrote has `text`.
fn until(p: &mut MoviePlayer, text: &str, limit: u64) -> String {
    let (t, mut out) = (Instant::now(), String::new());
    while !out.contains(text) {
        assert!(t.elapsed() < Duration::from_secs(limit), "{out}");
        assert!(frame(p) < Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(5));
        out.push_str(&p.take_output());
    }
    out
}

#[test]
fn an_endless_script_leaves_the_window_working() {
    for as3 in [true, false] {
        let t = Instant::now();
        let Some(mut p) = movie("trace('a'); while (true) {}", as3, "15") else {
            return;
        };
        assert!(t.elapsed() < Duration::from_secs(5), "opening");
        while p.held().is_none_or(|t| t < Duration::from_millis(400)) {
            assert!(frame(&mut p) < Duration::from_secs(1));
            assert!(t.elapsed() < Duration::from_secs(8), "never held");
        }
        assert_eq!(p.take_output(), "a\n", "at once");
        // Nothing asked of it meanwhile waits long.
        let t = Instant::now();
        p.set_playing(false);
        p.list_objects();
        p.context_menu();
        assert!(t.elapsed() < Duration::from_secs(1));
        p.stop_scripts();
        let says = if as3 { "Error #1503: " } else { "too long" };
        let out = until(&mut p, says, 5);
        assert!(!out.contains("RustError"), "{out}");
        // And the movie goes on.
        let t = Instant::now();
        while p.held().is_some() {
            frame(&mut p);
            assert!(t.elapsed() < Duration::from_secs(5));
        }
    }
}

/// A loop that traces: the latest is kept.
#[test]
fn endless_output_has_an_end() {
    let Some(mut p) = movie("var i = 0; while (true) trace('line', i++);", true, "15") else {
        return;
    };
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(4) {
        frame(&mut p);
    }
    let out = p.take_output();
    println!("{} bytes", out.len());
    assert!(out.len() <= 1 << 20 && out.ends_with('\n'));
}

/// The movie's own limit (Publish Settings' Script time limit): error 1502, which a script can
/// catch.
#[test]
fn the_time_limit_is_the_movies() {
    let script =
        "try { while (true) { Math.abs(1); } } catch (e:Error) { trace('caught', e.errorID); }";
    let Some(mut p) = movie(script, true, "1") else {
        return;
    };
    until(&mut p, "caught 1502", 5);
    // Not caught: said as the player says it, and over.
    let mut p = movie("while (true) {}", true, "1").unwrap();
    let out = until(&mut p, "Error #1502: ", 5);
    assert!(out.contains("timeout period of 15 seconds"), "{out}");
    let mut p = movie("while (true) {}", false, "1").unwrap();
    until(&mut p, "too long", 5);
}

#[test]
fn an_input_methods_text_arrives() {
    use egui::{Event, ImeEvent};
    let script = "import flash.text.*; import flash.events.*;
        var t:TextField = new TextField(); t.type = 'input'; t.width = 300; t.height = 20;
        t.y = 100; addChild(t); stage.focus = t;
        addEventListener(Event.ENTER_FRAME, function(e:Event):void { trace('[' + t.text + ']'); });";
    let Some(mut p) = movie(script, true, "15") else {
        return;
    };
    until(&mut p, "[]", 5);
    let field = p.text_field().expect("a text field has the focus");
    assert!(!field.password && field.area.top() > 1.0, "{field:?}");
    let preedit = |t: &str| {
        Event::Ime(ImeEvent::Preedit {
            text: t.into(),
            active_range_chars: Some(1..1),
        })
    };
    p.input(&preedit("\u{306b}\u{307b}"));
    until(&mut p, "[\u{306b}\u{307b}]", 5);
    p.input(&preedit(""));
    p.input(&Event::Ime(ImeEvent::Commit("\u{65e5}\u{672c}".into())));
    let out = until(&mut p, "[\u{65e5}\u{672c}]", 5);
    assert!(!out.contains("\u{307b}\u{65e5}"), "{out}");
}
