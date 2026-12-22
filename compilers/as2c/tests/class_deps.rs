//! Classes reached from other classes, as legacy 5.5 compiles its own `mx` classes from the legacy
//! Classes folder (corpus SWFs: mx.transitions.Tween, mx.core.UIObject, mx.controls.SimpleButton).

use std::sync::Arc;

fn compile(fs: as2c::MemoryFs, frame: &str) -> as2c::Compilation {
    let opts = as2c::Options {
        class_paths: vec!["src/".into()],
        version: Some(8),
        legacy_layout: true,
        units: vec![as2c::Unit {
            id: "u".into(),
            kind: as2c::UnitKind::Frame,
            file: "frame".into(),
            source: frame.as_bytes().to_vec(),
            include_dir: "fla".into(),
        }],
        ..Default::default()
    };
    let c = as2c::compile(&opts, Arc::new(fs), as2c::Emit::Classes, None);
    assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
    c
}

fn names(c: &as2c::Compilation) -> Vec<&str> {
    c.blocks.iter().map(|b| b.name.as_str()).collect()
}

/// A class imported and used only in another class's code is compiled too; the classes a
/// static initialiser uses come before the class (Tween's OnEnterFrameBeacon, BroadcasterMX).
#[test]
fn imported_classes_compiled_static_ones_first() {
    let fs = as2c::MemoryFs::new()
        .with(
            "src/p/A.as",
            "import p.B;\nimport p.C;\nclass p.A {\n static var x = B.init();\n function go():Void { C.run(); }\n}",
        )
        .with("src/p/B.as", "class p.B { static function init():Number { return 1; } }")
        .with("src/p/C.as", "class p.C { static function run():Void { } }");
    let c = compile(fs, "var a = new p.A();");
    assert_eq!(
        names(&c),
        ["__Packages.p.B", "__Packages.p.A", "__Packages.p.C"]
    );
}

/// An `#include` in a class body brings in its members (UIObject's ComponentVersion.as).
#[test]
fn include_in_class_body() {
    let fs = as2c::MemoryFs::new()
        .with("src/p/V.as", "class p.V {\n#include \"Version.as\"\n}")
        .with(
            "src/p/Version.as",
            "static var version:String = \"2.0.2.127\";",
        );
    let c = compile(fs, "var v = new p.V();");
    let text = as2c::avm1::disassemble(&c.blocks[0].actions, Default::default());
    assert!(text.contains("2.0.2.127"), "{text}");
}

/// An instance variable's initial value naming another instance member reads it from the
/// prototype (SimpleButton's `var rolloverSkin:Object = frs;`).
#[test]
fn instance_initialiser_reads_the_prototype() {
    let fs = as2c::MemoryFs::new().with(
        "src/p/S.as",
        "class p.S {\n var a = \"x\";\n var b:Object = a;\n}",
    );
    let c = compile(fs, "var s = new p.S();");
    let text = as2c::avm1::disassemble(&c.blocks[0].actions, Default::default());
    assert!(
        text.contains("'prototype'") || text.contains("\"prototype\""),
        "{text}"
    );
    assert!(
        !text.contains("'this'") && !text.contains("\"this\""),
        "{text}"
    );
}

/// A register local declared again without a value stores nothing (UIObject.__getTextFormat's
/// second `var j`).
#[test]
fn register_local_declared_twice() {
    let fs = as2c::MemoryFs::new().with(
        "src/p/R.as",
        "class p.R {\n function f(o:Object):Void {\n  var j:String;\n  for (j in o) { trace(j); }\n  var j:String;\n  for (j in o) { trace(j); }\n }\n}",
    );
    let once = compile(fs, "var r = new p.R();");
    let fs = as2c::MemoryFs::new().with(
        "src/p/R.as",
        "class p.R {\n function f(o:Object):Void {\n  var j:String;\n  for (j in o) { trace(j); }\n  for (j in o) { trace(j); }\n }\n}",
    );
    let twice = compile(fs, "var r = new p.R();");
    assert_eq!(once.blocks[0].actions, twice.blocks[0].actions);
}

/// The `nregs` of every DefineFunction2 in a class block, in order.
fn nregs(c: &as2c::Compilation) -> Vec<String> {
    let text = as2c::avm1::disassemble(&c.blocks[0].actions, Default::default());
    text.lines()
        .filter(|l| l.contains("DefineFunction2"))
        .filter_map(|l| l.split_whitespace().find(|w| w.starts_with("nregs:")))
        .map(str::to_owned)
        .collect()
}

/// An object-literal field gets no placeholder register when the function set a member of `this` of
/// that name before it, as legacy 8 compiles it (corpus: appleTrailers Header.show and
/// SubView.show, `this._x = …` then `{_x:0, …}`); without that member it gets one.
#[test]
fn field_after_this_member_takes_no_placeholder() {
    let class = |body: &str| {
        let fs = as2c::MemoryFs::new().with(
            "src/p/S.as",
            format!("class p.S extends MovieClip {{\n function show():Void {{\n{body}\n }}\n}}"),
        );
        nregs(&compile(fs, "var s = new p.S();"))
    };
    let with_member = class("  this._x = 400;\n  trace({_x:0, ease:Math.PI});");
    let without = class("  this._y = 400;\n  trace({_x:0, ease:Math.PI});");
    // The constructor, then show().
    assert_eq!(with_member.len(), 2);
    let n = |v: &[String]| v[1].trim_start_matches("nregs:").parse::<u32>().unwrap();
    assert_eq!(
        n(&with_member) + 1,
        n(&without),
        "{with_member:?} {without:?}"
    );
}

/// The disassembly of the first class block.
fn text(c: &as2c::Compilation) -> String {
    as2c::avm1::disassemble(
        &c.blocks[0].actions,
        as2c::avm1::DisasmOptions { resolve_pool: true },
    )
}

fn method(body: &str) -> String {
    let fs = as2c::MemoryFs::new().with(
        "src/p/S.as",
        format!("class p.S {{\n var reverse; var index;\n function f(a, b) {{\n{body}\n }}\n}}"),
    );
    text(&compile(fs, "var s = new p.S();"))
}

/// A variable a nested function reads as a member of `this` keeps its name in the outer function,
/// as legacy 5.5 compiles mx.data.binding.Binding.setUpListener (parameter `reverse`,
/// `this.reverse` in the listener's handleEvent).
#[test]
fn nested_this_member_keeps_outer_name() {
    let t = method(
        "  var o = new Object();\n  o.b = b;\n  o.h = function () { trace(this.b); };\n  return o;",
    );
    assert!(t.contains("(1:a, 0:b)") || t.contains("0:b"), "{t}");
    let t = method(
        "  var o = new Object();\n  o.b = b;\n  o.h = function () { trace(this.c); };\n  return o;",
    );
    assert!(!t.contains("0:b"), "{t}");
}

/// A local declared after a member of `this` of its name was read stays named (DefineLocal), as
/// legacy 5.5 compiles mx.data.binding.FieldAccessor (`this.index…` then `var index`).
#[test]
fn local_after_this_member_stays_named() {
    let t = method("  trace(this.index);\n  var index = Number(a);\n  trace(index + b);");
    assert!(
        t.contains("Push \"index\"") && t.contains("DefineLocal"),
        "{t}"
    );
    let t = method("  trace(this.reverse);\n  var index = Number(a);\n  trace(index + b);");
    assert!(!t.contains("DefineLocal"), "{t}");
}

/// `new` on a constructor in a register pushes the register and `undefined` for NewMethod, as
/// legacy 5.5 compiles mx.data.formatters.Custom (`var cls = …; new cls()`).
#[test]
fn new_on_register_uses_new_method() {
    let t = method("  var cls = a.k(b);\n  trace(cls);\n  return new cls();");
    assert!(t.contains("r:1, undefined\n    NewMethod"), "{t}");
}
