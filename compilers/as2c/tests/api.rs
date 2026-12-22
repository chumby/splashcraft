//! The library surface the CFL IDE (`ide-publish`) uses, exercised the way it uses it.

use std::sync::Arc;

#[test]
fn ide_publish_usage() {
    let units = vec![
        as2c::Unit {
            id: "scene:0#0#0".into(),
            kind: as2c::UnitKind::Frame,
            file: "Scene 1: Layer 1: frame 1".into(),
            source: b"stop();\n#initclip 2\ntrace(1);\n#endinitclip\n".to_vec(),
            include_dir: String::new(),
        },
        as2c::Unit {
            id: "inst#1".into(),
            kind: as2c::UnitKind::Button,
            file: "Scene 1: Layer 1: frame 1: btn".into(),
            source: b"on (release, keyPress \"<Enter>\") { play(); }".to_vec(),
            include_dir: String::new(),
        },
        as2c::Unit {
            id: "inst#2".into(),
            kind: as2c::UnitKind::Clip,
            file: "Scene 1: Layer 1: frame 1: mc".into(),
            source: b"onClipEvent (enterFrame) { _x++; }".to_vec(),
            include_dir: String::new(),
        },
    ];
    let opts = as2c::Options {
        class_paths: vec![],
        version: Some(8u8),
        trace: false.then(|| "no".to_owned()),
        frame: 1u32,
        files: Vec::<String>::new(),
        units,
        legacy_layout: true,
        ..as2c::Options::default()
    };
    let fs: Arc<dyn as2c::SourceProvider> = Arc::new(as2c::DiskFs);
    let c = as2c::compile(&opts, fs, as2c::Emit::Classes, None);
    for d in &c.diagnostics {
        let _: bool = d.severity == as2c::Severity::Error;
        let _: Option<&String> = d.unit.as_ref();
        if let Some(s) = &d.span {
            let _: &String = &s.file;
            let _: usize = s.line;
        }
        let _: &String = &d.message;
    }
    assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
    let mut frame_actions = Vec::new();
    let mut handlers: Vec<as2c::HandlerOutput> = Vec::new();
    let mut inits: Vec<as2c::InitClipOutput> = Vec::new();
    for u in c.units {
        let _: String = u.id;
        frame_actions.push(u.actions);
        handlers.extend(u.handlers);
        inits.extend(u.init_clips);
    }
    assert_eq!(frame_actions[0], vec![0x07, 0x00]);
    assert_eq!(inits.len(), 1);
    let order: u32 = inits[0].order.unwrap_or(0);
    assert_eq!(order, 2);
    assert_eq!(handlers.len(), 2);
    // release (0x08) + key 13 in bits 9-15.
    let cond: u16 = handlers[0].button_condition();
    assert_eq!(cond, 0x08 | (13 << 9));
    let events: u32 = handlers[1].events;
    assert_eq!(events, 0x2);
    let _key: Option<u8> = handlers[1].key;
    let blocks: Vec<(String, Vec<u8>)> = c
        .blocks
        .into_iter()
        .filter(|b| !b.name.is_empty())
        .map(|b| (b.name, b.actions))
        .collect();
    assert!(blocks.is_empty());
}

#[test]
fn compile_is_send() {
    fn is_send<T: Send>(_: T) {}
    let opts = as2c::Options::default();
    is_send(opts.clone());
    is_send(std::thread::spawn(move || {
        as2c::compile(
            &opts,
            Arc::new(as2c::MemoryFs::new()),
            as2c::Emit::Classes,
            None,
        )
    }));
}

#[test]
fn memory_fs_class_and_include() {
    let fs = as2c::MemoryFs::new()
        .with(
            "src/a/B.as",
            "class a.B { var x:Number = 1; function get y():Number { return x; } }",
        )
        .with("fla/lib.as", "var fromInclude = 1;");
    let opts = as2c::Options {
        class_paths: vec!["src/".into()],
        files: vec!["a/B.as".into()],
        units: vec![as2c::Unit {
            id: "u".into(),
            kind: as2c::UnitKind::Frame,
            file: "frame".into(),
            source: b"#include \"lib.as\"\nvar b:a.B = new a.B(); trace(b.y);".to_vec(),
            include_dir: "fla".into(),
        }],
        ..Default::default()
    };
    let c = as2c::compile(&opts, Arc::new(fs), as2c::Emit::Classes, None);
    assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
    assert_eq!(c.blocks.len(), 1);
    assert_eq!(c.blocks[0].name, "__Packages.a.B");
    let text = as2c::avm1::disassemble(&c.units[0].actions, Default::default());
    assert!(text.contains("__get__y"), "{text}");
    assert!(text.contains("fromInclude"), "{text}");
}

#[test]
fn syntax_errors_have_positions() {
    let d = as2c::check_syntax("trace(1;\n", "frame");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].span.as_ref().unwrap().line, 1);
}

/// The SceneResolver shape of the earlier as2c, which the CFL IDE implements.
struct Scenes;

impl as2c::SceneResolver for Scenes {
    fn scene_start(&self, unit: &str, scene: &str) -> Option<u32> {
        assert_eq!(unit, "s1");
        (scene == "Scene 2").then_some(10)
    }
    fn next_scene(&self, _unit: &str) -> Option<u32> {
        Some(10)
    }
    fn prev_scene(&self, _unit: &str) -> Option<u32> {
        None
    }
    fn label_frame(&self, _unit: &str, label: &str) -> Option<u32> {
        (label == "intro").then_some(5)
    }
}

fn scene_unit(src: &str) -> as2c::Compilation {
    let opts = as2c::Options {
        scenes: Some(Arc::new(Scenes)),
        units: vec![as2c::Unit {
            id: "s1".into(),
            kind: as2c::UnitKind::Frame,
            file: "frame".into(),
            source: src.as_bytes().to_vec(),
            include_dir: String::new(),
        }],
        ..Default::default()
    };
    as2c::compile(
        &opts,
        Arc::new(as2c::MemoryFs::new()),
        as2c::Emit::Classes,
        None,
    )
}

#[test]
fn scene_resolver() {
    let c = scene_unit(
        "gotoAndStop(\"Scene 2\", 3); nextScene(); ifFrameLoaded(\"intro\") { play(); }",
    );
    assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
    let text = as2c::avm1::disassemble(&c.units[0].actions, Default::default());
    assert!(text.contains("GotoFrame 12"), "{text}");
    assert!(text.contains("GotoFrame 10"), "{text}");
    assert!(text.contains("WaitForFrame 4 1"), "{text}");
    let c = scene_unit("gotoAndStop(\"Nope\", 1);");
    assert_eq!(c.diagnostics[0].message, "Scene 'Nope' not found");
    let c = scene_unit("prevScene();");
    assert_eq!(
        c.diagnostics[0].message,
        "prevScene() : there is no such scene"
    );
}
