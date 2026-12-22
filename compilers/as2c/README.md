# as2c — ActionScript 1/2 compiler

A clean-room ActionScript 1.0 and 2.0 compiler in pure Rust. It produces AVM1 bytecode laid out
the way the legacy 5.5 authoring tool lays it out, so a movie published by SplashCraft matches one
published by the legacy tool block for block. A second flavor follows the older legacy 8 output.
It is SplashCraft's AS2 compiler.

Licence: MIT OR Apache-2.0. The code was written from scratch; the legacy tool's behaviour was
learned from the SWF files it publishes. The intrinsic class declarations in `std/`, `std8/`,
`std9/`, `std10/` and `stdext/` are original files written from the public API. `stdmx/` holds
only the names of the version 2 component classes (class, superclass, method names, getters and
setters), taken from published SWFs.

## Using it

```rust
use as2c::{compile, DiskFs, Emit, MemoryFs, Layered, Options, SourceProvider, Unit, UnitKind};
use std::sync::Arc;

let fs: Arc<dyn SourceProvider> = Arc::new(Layered::new(vec![
    Arc::new(MemoryFs::new().with("src/a/B.as", "class a.B { }")),
    Arc::new(DiskFs),
]));
let opts = Options {
    class_paths: vec!["src/".into()],
    version: Some(8),
    files: vec!["a/B.as".into()],
    units: vec![Unit {
        id: "scene1/frame1".into(),
        kind: UnitKind::Frame,
        file: "Scene 1, Layer 'actions', Frame 1".into(),
        source: b"stop();".to_vec(),
        include_dir: "fla/".into(),
    }],
    ..Options::default()
};
let c = compile(&opts, fs, Emit::Classes, None);
// c.units[i].actions / .init_clips / .handlers, c.blocks (__Packages.*), c.diagnostics
```

- `compile` never prints, panics on bad input or exits. It keeps no global state and is `Send`.
- **Units.** Each script is one unit:
  - `Frame`: a timeline frame's script. Its `#initclip [n]` blocks come back in `init_clips`.
  - `Button`: `on (...)` handlers. Each `HandlerOutput` carries its condition bits and key, and
    `button_condition()` gives the 16-bit word.
  - `Clip`: `onClipEvent (...)` and `on (...)` handlers, with CLIPEVENTFLAGS.

  A unit with an error is left out; the other units are still compiled.
- **Classes.** Class files are found on `Options::class_paths`, then in the built-in intrinsics.
- **Diagnostics.** Each carries a severity, a `Code`, the message, a `Span` (file, byte range,
  1-based line, column) and the unit id.
- `check_syntax(src, file)` parses one script for "Check Syntax" and live error marks.
- **Options.**
  - `version`: the SWF version.
  - `as1`: ActionScript 1.0.
  - `trace`: `Some("no")` omits trace actions; another name calls that function instead.
  - `scenes`: a `SceneResolver` for `gotoAndPlay("Scene 2", 1)` and labels.
  - `include_paths`: the folders `#include` searches.
  - `flavor`: `Legacy55` (the default) or `Legacy8`.
  - `debug`: output as Debug Movie writes it, with no push merging and no registers.
- `decompile` turns AVM1 actions back into ActionScript 1.0.
- The library builds for `wasm32-unknown-unknown` and has no dependencies.

## What it compiles

- **Frame scripts, handlers, `#initclip`, `#include`.** Function hoisting, frame-level
  `DefineLocal`, the constant pool, push merging, loop and branch layout, `switch`, `for`…`in`,
  `try`/`catch`/`finally` (including typed catch clauses), `with`, `tellTarget` and
  `ifFrameLoaded`.
- **Built-in actions.** `gotoAndPlay`/`gotoAndStop` with scenes, `getURL`/`loadMovie`/
  `loadVariables` and their flag forms, `fscommand`, `startDrag`, `duplicateMovieClip`, property
  access, the string functions, `get`, `eval`, `set`, `getProperty`/`setProperty`, casts and the
  SWF 4 operators.
- **DefineFunction2.** Preload and suppress flags, and registers allocated as the legacy tool
  allocates them.
- **Classes.** Packages, constructors and prototypes, initialized variables, getters and setters
  (`addProperty`), `ASSetPropFlags`, implicit `super()` and implicit `this.` for members.
- **Type checking**, kept as lax as the legacy tool's: unknown types, literal type mismatches,
  missing members on non-dynamic classes, static members through instances.
- **Constant folding.** Arithmetic, string concatenation, `Math` and `Key` constants, `newline`,
  and constant `if`/`while` conditions.

## Testing

```
cargo test -p as2c --release                                  # API, output and diagnostics
cargo check -p as2c --lib --target wasm32-unknown-unknown      # browser build
```
