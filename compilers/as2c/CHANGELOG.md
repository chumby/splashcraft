# Changelog

Changes to the library API and to the output a caller sees. **Breaking** marks changes that can
stop callers from compiling or change their output for the same input.

## Unreleased

- New module `decompile`: `decompile(actions, Options { version })` gives the ActionScript 1.0
  source of an action block. If that source is compiled again as ActionScript 1.0, it gives the
  same actions for code this compiler or legacy 5.5 wrote. `Err` (with the action's offset)
  for code it can't structure. `as2c decompile FILE [version]`; `as2c decompile-check` scores it
  on the `out/cases` blocks.
- **Breaking:** `decompile::Options` has `classes` (default on). With it, an ActionScript 2.0 class block
  decompiles to its class file (`decompile_source` returns `Source::Class { name, text }`): a
  `dynamic class` with `extends`/`implements`, constructor, methods, statics, getters and setters,
  variable initial values, and typed `catch` clauses. An interface decompiles to `interface I {}`.
  Loops that can be `for` or `while`, the names of locals, and the field names of object
  literals are chosen by compiling candidates until the function's registers match.
- Decompiler registers: `var x;` for a declaration that stores undefined (it counts one use less
  than `var x = undefined;`); candidates that declare a local again in each block that sets it,
  and, for a function whose registers still differ, again at one or two of its assignments (a
  repeated `var` restarts the count); functions with `super` are tried as class members.
  `as2c decompile-check`: 254 of 259 class blocks byte for byte (none differ in registers now),
  frame scripts 602 of 603.
- **Breaking:** `decompile::Options` has `scenes` (name, first frame) and is no longer `Copy`. A
  `GotoFrame2` with a scene bias decompiles to `gotoAndPlay("Scene 2", f)`; a scene not listed is
  named `"Scene at frame N"` under a comment (it was a "scene bias" comment and a jump without
  the scene). `as2c decompile-check` passes the case's scenes to the decompiler and the compiler.
- Decompiler registers: a for-in loop over a variable declared earlier is written `for (k in o)`
  (a repeated `var` made the compiler count its uses differently); the register count of each
  function is compared too, and an object field may keep its own name while the local holding its
  value has another.
- **Breaking:** the functions that are actions of their own (`gotoAndStop`, `getTimer`, `chr`…) are
  taken in any case, as in legacy 5.5, and before a function, variable, parameter or class member
  of that name; in MovieClip's subclasses the clip's own (`stop()`) stay its methods, in any case
  too, and in static methods they are the timeline's. `getVersion()` is `/:$version`. Calling an
  object but for its case (`array(1)`, `new date()`) is an error, in SWF 5 and 6 also giving a variable of such a name
  a value with `=`.
  Argument counts and those names are checked in ActionScript 1.0 too.
- `scope::Analysis::layout` takes a `ClipMethod`, `check_syntax_for` whether it is ActionScript 1.0.
- **Breaking:** legacy 5.5's reserved words (`on`, `static`, `and`, `tellTarget`…) can't be names,
  members after a point or object keys, with its errors; the ActionScript 2.0 ones can in 1.0.
  `undefined`, `null`, `true` and `false` can be declared.
- `int`, `Number` and `String` are the conversions however a call capitalises them (`Int(v)`,
  `string(n)`), as in legacy 5.5; they were an error in classes.
- `std9` and `std10`: the members players 9 and 10 have (`Stage.fullScreenSourceRect`,
  `BitmapData.compare`, `Microphone.setCodec`…), used for those versions; callers giving the
  folders as class paths put them before `std8`. **Breaking:** `Stage.displayState` and `checkPolicyFile`
  of Sound and MovieClipLoader need version 9, as in legacy 5.5.
- **Breaking:** `Options::lite`, for players that have `fscommand2`; others get an error for it.
- Legacy 5.5's own classes (`mx.*`) aren't checked, as there. A class variable may start as its
  own class (in a package, with a constructor) and as `Class.member.member`. An interface has the
  members of those it extends. `ExtendedKey`, `MMExecute`, `profile`, `System.security.sandboxType`
  are known, `_focusRect` is Boolean.

- Classes and scripts are checked as legacy 5.5 checks them, with its messages and lines (module
  `check`): types of values assigned, passed and returned, argument counts, members that don't
  exist or are private, static and instance members mixed up, missing interface methods and
  `return`s, classes extending themselves, duplicate and overriding declarations. ActionScript 1
  isn't checked; names-only classes (`stdmx`) are untyped. All of a file's errors are reported, one per
  line. **Breaking:** code legacy 5.5 refuses no longer compiles.
- A class name is looked up in wildcard imports, then explicit imports, then the top level, then
  its own package, as in legacy 5.5. **Breaking:** another class can be meant.
- `std`, `std8` and `stdext`: members that were missing are declared, some types changed, and XML,
  XMLNode, XMLSocket, Button and Object are no longer dynamic, nor are MovieClip's subclasses.

- A variable a nested function reads as a member of `this` keeps its name in the outer
  function (legacy 5.5's `mx.data.binding.Binding.setUpListener`); a local declared after
  a member of `this` of its name stays named (`FieldAccessor`, `var index`); object-literal
  field names take their placeholder registers in textual order among the locals;
  `new` on a constructor in a register is `Push r, undefined` + `NewMethod`
  (`mx.data.formatters.Custom`). **Breaking:** registers change for such functions.
- An object-literal field whose name was a member of `this` earlier in the function
  (`this._x = …` then `{_x:0}`) takes no placeholder register, as legacy 8 compiles it.
  **Breaking:** `nregs` changes for such functions.
- `Number.POSITIVE_INFINITY` and `NEGATIVE_INFINITY` are folded to constants, and a class's
  inherited static named through that class (`Sub.f()`) goes through the class declaring it
  (`Base.f()`), as legacy 5.5 compiles its mx.data classes. **Breaking:** output changes for
  code using them.

- Classes found only through another class's imports are compiled (before, a class imported
  and used only in class code was named but never loaded, so not compiled: legacy 5.5's
  `mx.transitions.Tween` lost `OnEnterFrameBeacon` and `BroadcasterMX`). **Breaking:** output
  changes for such documents (more classes).
- The classes a class's static initialisers use are written before it.
- `#include` in a class body brings in the included file's members (relative to the class
  file); before, it was skipped (`mx.core.UIObject`'s `ComponentVersion.as`).
- An instance variable's initial value naming another instance member reads
  `<class>.prototype.<name>` (it was `this.<name>`).
- A register local declared again without a value stores nothing.

- Permit debugging (`Options::debug`) now matches legacy 5.5's debug output:
  - one value per push;
  - a constructor's `super()` without registers is `Push "super"; CallFunction`.
- New, for the SWD: `Block::lines`, `UnitOutput::lines`, `InitClipOutput::lines` and
  `HandlerOutput::lines` hold (line, offset) where each statement's code starts. They are
  only filled with `debug`. Also new: `HandlerOutput::line` (the handler's own line) and
  `Block::file` (the class file).
- `emit::assemble_lines` returns the bytes with the offsets of `Ins::Line` markers.
- **Breaking:** code that builds these output structs field by field must add the new
  fields.
- **Breaking:** product names left the API. `Flavor::Cs55` is now `Flavor::Legacy55`,
  `Flavor::Flash8` is `Flavor::Legacy8`, `Options::flash` is `Options::legacy_layout`, the
  built-in `intrinsics::STDFLASH` is `intrinsics::STDEXT`, and the `stdflash/` folder is
  `stdext/`.
- First release of the clean-room compiler. It is API-compatible with the surface of the
  earlier as2c compiler that SplashCraft used:
  - `compile`, `Options`, `Unit`, `UnitKind`, `Emit`, `Compilation`, `Block`, `UnitOutput`,
    `InitClipOutput`, `HandlerOutput::button_condition`;
  - `Diagnostic`/`Span`/`Code`/`Severity`, `Listener`/`Event`;
  - `SourceProvider` with `DiskFs`, `MemoryFs` and `Layered`;
  - `SceneResolver`, `check_syntax` and `Flavor`.
- There is no MTASC mode: the output always follows legacy 5.5. `Options::flash` (now
  `Options::legacy_layout`) is accepted and ignored. `Emit::Swf` (injecting into a SWF) is not provided.
- `SceneResolver` has the earlier as2c's shape:
  - `scene_start(unit, scene)`, `next_scene(unit)` and `prev_scene(unit)` are required;
  - `label_frame(unit, label)` has a default;
  - `unit` is the `Unit::id` being compiled;
  - scene starts are 0-based global frames, and `label_frame` is the 1-based absolute frame.

  A scene the resolver doesn't know is the error `Scene '<name>' not found`. A missing
  next/previous scene is `nextScene() : there is no such scene` (or `prevScene()`).
  (Fixed: an earlier draft of this crate had a different trait, with no unit argument and
  `adjacent_scene`.) `tests/api.rs` implements the trait the way the IDE will.
- New `Options::debug`: compile as Debug Movie does, with no push merging and no registers.
- `Diagnostic::message` uses legacy 5.5's wording. `mtasc_text` is a one-line
  `file:line: Error: message`, not MTASC's text.
- New `Options::source_encoding` (`SourceEncoding::Utf8`, the default, or `MacRoman` or
  `Windows1252`). It sets how `.as` files without a byte-order mark are read, as legacy
  5.5's "default encoding" preference does. Corpus SWFs published on a Mac need `MacRoman`.
