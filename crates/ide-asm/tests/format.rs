//! The assembly formats: text in, bytes out, the same text back.

use ide_asm::{avm1, avm2};

/// An AVM1 block with each kind of operand: pool references, labels, a function, a with
/// block and a try block, read and written back as the same text.
#[test]
fn avm1_text_round_trip() {
    let src = r#".doaction frame=1
  ConstantPool "a", "b"
  Push c:0 "a", 1, 2.5, "s", true, null, undefined, r:1
  Pop
  DefineFunction2 "f" (r1:"x", r0:"y") regs=3 flags=preloadThis|suppressArguments {
    Push r:1
    Return
  }
  With {
    Push c:1 "b"
    GetVariable
    Pop
  }
  Try catch="e" {
    Push 1
    Throw
  } catch {
    Pop
  }
L1:
  Push false
  If L1
  Jump L2
  GetURL "http://x/", "_blank"
  GotoFrame2 play bias=2
L2:
  Stop
.end
"#;
    let blocks = avm1::assemble(src).unwrap();
    assert_eq!(blocks.len(), 1);
    let bytes = &blocks[0].bytes;
    let back = avm1::disassemble(bytes, &Default::default());
    let again = avm1::assemble(&format!(".doaction frame=1\n{back}.end\n")).unwrap();
    assert_eq!(&again[0].bytes, bytes, "{back}");
    for line in [
        "DefineFunction2 \"f\" (r1:\"x\", r0:\"y\")",
        "With {",
        "} catch {",
        "If L1",
        "Jump L2",
    ] {
        assert!(back.contains(line), "{line}\n{back}");
    }
}

/// Errors name the line they are on.
#[test]
fn avm1_errors() {
    let e = avm1::assemble(".doaction frame=1\n  Push 1\n  Jump Nowhere\n.end\n").unwrap_err();
    assert_eq!(e.line, 3, "{e:?}");
    let e = avm1::assemble(".doaction frame=1\n  Frobnicate\n.end\n").unwrap_err();
    assert_eq!(e.line, 2, "{e:?}");
    let e = avm1::assemble(".doaction frame=1\n  Push \"open\n.end\n").unwrap_err();
    assert_eq!(e.line, 2, "{e:?}");
}

/// An AVM2 block written by hand: one script whose initializer traces a string. It
/// assembles, and is listed back as the same text.
#[test]
fn avm2_text_round_trip() {
    let src = r#".abc minor=16 major=46
.method m0 returns=* flags=0
.script s0 init=m0
  trait slot QName(PackageNamespace(""), "n") id=1 type=QName(PackageNamespace(""), "int") value=Integer(7)
.end
.body m0 maxstack=2 locals=1 initscope=0 maxscope=1
  getlocal0
  pushscope
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "hello"
  callpropvoid QName(PackageNamespace(""), "trace"), 1
  pushbyte -3
  pop
L1:
  pushfalse
  iftrue L1
  returnvoid
.end
.endabc
"#;
    let blocks = avm2::assemble(src).unwrap();
    assert_eq!(blocks.len(), 1);
    let back = avm2::disassemble(&blocks[0].abc, "", Default::default(), None);
    assert_eq!(
        back,
        src.replace(".end\n.body", ".end\n; script s0 initializer\n.body")
    );
    // With the pool listed, the bytes come back as well.
    let bytes = as3c_abc::write(&blocks[0].abc);
    let pooled = avm2::disassemble(
        &blocks[0].abc,
        "",
        avm2::Options {
            pool: true,
            strip_debug: false,
        },
        None,
    );
    let again = avm2::assemble(&pooled).unwrap();
    assert_eq!(as3c_abc::write(&again[0].abc), bytes, "{pooled}");
}

#[test]
fn avm2_errors() {
    let bad = ".abc minor=16 major=46\n.method m0 returns=* flags=0\n.body m0 maxstack=1 locals=1 initscope=0 maxscope=1\n  getlocal0\n  jump Nowhere\n.end\n.endabc\n";
    let e = avm2::assemble(bad).unwrap_err();
    assert_eq!(e.line, 5, "{e:?}");
    let e = avm2::assemble(&bad.replace("jump Nowhere", "frobnicate")).unwrap_err();
    assert_eq!(e.line, 5, "{e:?}");
}

/// Action and instruction names are read in any case.
#[test]
fn names_in_any_case() {
    let canon = ".doaction frame=1\n  Push \"a\"\n  GetVariable\n  Pop\n  End\n.end\n";
    let mixed = ".doaction frame=1\n  push \"a\"\n  GETVARIABLE\n  pOp\n  end\n.end\n";
    let a = avm1::assemble(canon).unwrap();
    let b = avm1::assemble(mixed).unwrap();
    assert_eq!(a[0].bytes, b[0].bytes);
    let abc = ".abc minor=16 major=46\n.method m0 returns=* flags=0\n.script s0 init=m0\n.end\n\
               .body m0 maxstack=1 locals=1 initscope=0 maxscope=1\n  GetLocal0\n  PushScope\n  ReturnVoid\n.end\n.endabc\n";
    let x = avm2::assemble(abc).unwrap();
    let y = avm2::assemble(
        &abc.replace("GetLocal0", "getlocal0")
            .replace("PushScope", "pushscope")
            .replace("ReturnVoid", "returnvoid"),
    )
    .unwrap();
    assert_eq!(as3c_abc::write(&x[0].abc), as3c_abc::write(&y[0].abc));
}

/// `c:"text"`: the pool entry for that text, added to the ConstantPool before it, or to a
/// new one at the block's start.
#[test]
fn pooled_strings() {
    let pushes = |src: &str| {
        let b = avm1::assemble(src).unwrap();
        avm1::disassemble(&b[0].bytes, &Default::default())
    };
    // No ConstantPool: one is made at the start.
    let back = pushes(".doaction frame=1\n  Push c:\"x\", c:\"y\", c:\"x\"\n  Pop\n.end\n");
    let want =
        ".doaction frame=1\n  ConstantPool \"x\", \"y\"\n  Push c:0, c:1, c:0\n  Pop\n.end\n";
    let want = pushes(want);
    assert_eq!(back, want);
    // A ConstantPool before: found there, or added to its end; inside functions too.
    let back = pushes(
        ".doaction frame=1\n  ConstantPool \"a\", \"b\"\n  Push c:\"b\", c:\"new\"\n  \
         DefineFunction \"f\" () {\n    Push cw:\"inner\"\n  }\n.end\n",
    );
    let want = pushes(
        ".doaction frame=1\n  ConstantPool \"a\", \"b\", \"new\", \"inner\"\n  Push c:1, c:2\n  \
         DefineFunction \"f\" () {\n    Push cw:3\n  }\n.end\n",
    );
    assert_eq!(back, want);
    // A later ConstantPool replaces the earlier one for what follows it.
    let back = pushes(
        ".doaction frame=1\n  ConstantPool \"a\"\n  Push c:\"a\"\n  ConstantPool \"z\"\n  Push c:\"a\"\n.end\n",
    );
    let want = pushes(
        ".doaction frame=1\n  ConstantPool \"a\"\n  Push c:0\n  ConstantPool \"z\", \"a\"\n  Push c:1\n.end\n",
    );
    assert_eq!(back, want);
    // Past entry 255, two bytes.
    let many: Vec<String> = (0..300).map(|k| format!("\"s{k}\"")).collect();
    let src = format!(
        ".doaction frame=1\n  ConstantPool {}\n  Push c:\"s299\"\n.end\n",
        many.join(", ")
    );
    assert!(pushes(&src).contains("Push c:299"), "{}", pushes(&src));
    // A plain string stays a string, not a pool entry.
    assert!(pushes(".doaction frame=1\n  Push \"lit\"\n.end\n").contains("Push \"lit\""));
}

/// Macros through the assemblers: the same bytes as the text written out, and errors said of
/// the line written.
#[test]
fn macros_in_listings() {
    let with = r#".define VERBOSE 1
.macro say what
  Push c:%what
  Trace
.endm
.doaction frame=1
  say "a"
.if VERBOSE
  .rept 2, k
  say "b%k"
  Push %(k + 10)
  Pop
  .endr
.endif
.end
"#;
    let without = r#".doaction frame=1
  ConstantPool "a", "b%k"
  Push c:0
  Trace
  Push c:1
  Trace
  Push 10
  Pop
  Push c:1
  Trace
  Push 11
  Pop
.end
"#;
    let a = avm1::assemble(with).unwrap();
    let b = avm1::assemble(without).unwrap();
    assert_eq!(a[0].bytes, b[0].bytes);
    assert_eq!(a[0].line, 6);
    // An error in a macro's line is said of the line that used it.
    let e = avm1::assemble(".macro bad\n  Frobnicate\n.endm\n.doaction frame=1\n  bad\n.end\n")
        .unwrap_err();
    assert_eq!(e.line, 5, "{e:?}");
    assert!(e.message.contains("in macro bad, line 2"), "{e:?}");
    // In .avm2 text too.
    let abc = ".macro enter\n  getlocal0\n  pushscope\n.endm\n.abc minor=16 major=46\n.method m0 returns=* flags=0\n.script s0 init=m0\n.end\n\
               .body m0 maxstack=1 locals=1 initscope=0 maxscope=1\n  enter\n  returnvoid\n.end\n.endabc\n";
    let plain = abc
        .replace(".macro enter\n  getlocal0\n  pushscope\n.endm\n", "")
        .replace("  enter\n", "  getlocal0\n  pushscope\n");
    let x = avm2::assemble(abc).unwrap();
    let y = avm2::assemble(&plain).unwrap();
    assert_eq!(as3c_abc::write(&x[0].abc), as3c_abc::write(&y[0].abc));
    assert_eq!(x[0].line, 5);
}
