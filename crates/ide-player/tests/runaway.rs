//! Scripts that call themselves without end: the movie goes on, or stops, the program doesn't.

use ruffle_core::backend::log::LogBackend;
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{FloatDuration, PlayerBuilder};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

struct Out(Rc<RefCell<String>>);

impl LogBackend for Out {
    fn avm_trace(&self, m: &str) {
        self.0.borrow_mut().push_str(m);
        self.0.borrow_mut().push('\n');
    }
    fn avm_warning(&self, _: &str) {}
}

/// What a movie whose first frame has `script` writes in three frames, on a stack as a
/// program's main thread has it.
fn run(script: &'static str, as3: bool) -> String {
    let go = move || {
        use ide_command::frames::{Op, apply};
        use ide_command::publish_settings as ps;
        let mut doc = ide_model::Document::new_blank("t");
        let mut x = ps::new_document("t");
        let version = if as3 { "3" } else { "2" };
        ps::set(&mut x, ps::SWF, "ActionScriptVersion", version);
        doc.publish_settings = Some(x);
        let scene = ide_model::TimelineRef::Scene(0);
        let op = Op::Script(0, Some(script.into()));
        let c = apply(&doc, &scene, &[0], &op, 1).unwrap();
        ide_command::apply(&mut doc, &c).unwrap();
        let p = ide_publish::publish(Arc::new(doc), &ide_publish::Options::default());
        assert!(p.messages.is_empty(), "{:?}", p.messages);
        let out = Rc::new(RefCell::new(String::new()));
        let movie = SwfMovieData::from_data(&p.swf, "file:///t.swf".into(), None, None).unwrap();
        let player = PlayerBuilder::new()
            .with_log(Out(out.clone()))
            .with_movie(movie)
            .with_autoplay(true)
            .build();
        for _ in 0..3 {
            player.lock().unwrap().tick(FloatDuration::from_secs(0.05));
        }
        out.take()
    };
    let thread = std::thread::Builder::new().stack_size(8 << 20);
    thread.spawn(go).unwrap().join().unwrap()
}

#[test]
fn endless_recursion_is_an_error() {
    let f = "function f(n:int):int { return f(n + 1) + 1; }\n";
    let caught =
        "try { f(0); } catch (e:StackOverflowError) { trace('caught', e.errorID, e.message); }
         try { f(0); } catch (e:Error) { trace('again', e.errorID); }";
    let script: &'static str =
        Box::leak(format!("import flash.errors.StackOverflowError;\n{f}{caught}").into());
    assert_eq!(
        run(script, true),
        "caught 1023 Error #1023: Stack overflow occurred.\nagain 1023\n"
    );
    // Not caught: the script ends there.
    let script: &'static str = Box::leak(format!("{f}trace('a'); f(0); trace('b');").into());
    let out = run(script, true);
    println!("{out}");
    assert!(out.starts_with("a\n") && !out.contains("\nb\n"), "{out}");
    // Through the player's own code.
    let out = run(
        "var o:Object = {}; o.toString = function():String { return 'x' + this; };
         try { trace(o); } catch (e:Error) { trace('caught', e.errorID); }",
        true,
    );
    assert_eq!(out, "caught 1023\n");
    let out = run(
        "var a:Array = [2, 1];
         function by(x:*, y:*):int { a.sort(by); return 0; }
         try { a.sort(by); } catch (e:Error) { trace('caught', e.errorID); }",
        true,
    );
    assert_eq!(out, "caught 1023\n");
    let out = run(
        "function f(n) { return f(n + 1) + 1; }\ntrace('a'); f(0);",
        false,
    );
    assert!(out.starts_with("a\n"), "{out}");
}

/// Calls as deep as programs use them are no error.
#[test]
fn deep_recursion_is_fine() {
    let out = run(
        "function f(n:int):int { return n == 0 ? 0 : f(n - 1) + 1; }\ntrace(f(1000));
         var deep:int = 0; function g():void { deep++; g(); }
         try { g(); } catch (e:Error) { trace(deep > 1000); }",
        true,
    );
    assert_eq!(out, "1000\ntrue\n");
}
