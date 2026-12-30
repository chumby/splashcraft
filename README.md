# SplashCraft

SplashCraft is an authoring tool for SWF animations and ActionScript, written in Rust. It
opens, edits and saves FLA and XFL documents, draws and animates on a timeline, compiles
ActionScript 1.0, 2.0 and 3.0 with compilers of its own, publishes SWF movies, and plays them
with a built-in player. It runs on Linux, Windows and macOS.

![SplashCraft editing a clock movie: the stage, the timeline, the Scripts panel and the Properties panel](site/screenshot.png)

- **JSFL, fully supported:** every documented object, method and property of the scripting
  API, so existing commands, panels and tools run unchanged, plus fixes for the legacy API's
  bugs and extensions where it fell short.
- **Bytecode disassemblers and macro assemblers** for AVM1 (ActionScript 1.0 and 2.0) and AVM2
  (ActionScript 3.0): a movie's, SWC's or ABC file's scripts as text that assembles back to the
  same bytes, and assembly with macros into a new movie or back into the one it came from. In
  the app (Compile to Assembly, Test Assembly) and on the command line (`splashcraft-cli disasm`,
  `splashcraft-cli asm`).
- **Script decompilation:** AVM1 bytecode back into ActionScript 1.0 source, and AVM2 bytecode
  into ActionScript 3.0, including code other compilers wrote.
- **C, C++ and Rust code in movies:** a WebAssembly module becomes an ActionScript 3.0 class
  (File > Import > Import WebAssembly, or `splashcraft-cli wasm`) that runs in any ActionScript
  3.0 player from version 10.2, with a basic system interface (WASI) for C programs.
- **Reference manuals** for ActionScript 1.0, 2.0 and 3.0, their classes, JSFL, and AVM1 and AVM2
  bytecode, written from scratch with tested examples ([`manuals/`](manuals)): in the app (Help >
  Manuals) and [on the web](https://chumby.github.io/splashcraft/manuals/).

Downloads are on the [Releases](../../releases) page, and the user guide is on the project's
web pages (also in the app: Help > SplashCraft Help).

## Building

You need [Rust](https://rustup.rs) (stable). Then:

```sh
cargo run -p splashcraft --release
```

On Linux, the window needs the Wayland and xkbcommon development files
(`sudo apt install libxkbcommon-dev libwayland-dev` on Debian and Ubuntu) and sound needs
ALSA's (`libasound2-dev`). Everything else is Rust.

Packages (deb, rpm, AppImage, Flatpak, snap, the Windows installer, the macOS app) are built
by the scripts in [`packaging/`](packaging/README.md).

## Checks

```sh
tools/ci.sh        # formatting, clippy, the tests, the WebAssembly build
```

## What is in here

| Folder | |
|---|---|
| `crates/splashcraft` | The application |
| `crates/ide-*` | Its parts: documents (`ide-model`, `ide-xfl`, `ide-flabin`), editing (`ide-command`), drawing (`ide-render`, `ide-geom`), publishing (`ide-publish`), the player (`ide-player`), JSFL scripting (`ide-jsfl`), the bytecode disassemblers and assemblers (`ide-asm`), WebAssembly to ActionScript 3.0 classes (`ide-wasm`), the MCP server (`ide-mcp`), the `splashcraft-cli` command-line tool (`ide-cli`) and more |
| `compilers/as2c` | The ActionScript 1.0 and 2.0 compiler, and the AVM1 decompiler |
| `compilers/as3c` | The ActionScript 3.0 compiler, a port of the Apache Flex SDK's, and the AVM2 decompiler |
| `crates/playerglobal`, `crates/aslibs` | Generators of the player and library declarations ActionScript 3.0 compiles against |
| `third_party/ruffle` | The parts of [Ruffle](https://ruffle.rs) the player is built from, with SplashCraft's changes |
| `packaging` | Package build scripts |
| `site` | The project's web pages |

## How this repository is kept

SplashCraft is developed in a separate repository; this one is updated from it from time to
time, a commit for each update. Issues are welcome here.

## Licence

SplashCraft is licensed under either the [MIT licence](LICENSE-MIT) or the
[Apache License 2.0](LICENSE-APACHE), at your option. Parts of it come from other projects
under their own licences; see [NOTICE](NOTICE).

chumby is a trademark of Blue Octy LLC. ActionScript is either a registered
trademark or trademark of Adobe in the United States and/or other countries. SplashCraft is not
affiliated with Adobe.
