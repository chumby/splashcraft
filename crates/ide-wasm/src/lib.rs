//! WebAssembly modules as ActionScript 3.0 classes.
//!
//! [`convert`] turns a `.wasm` file, which any LLVM compiler (C, C++, Rust, Zig, Swift…) can
//! write, into AVM2 bytecode: a class whose public methods are the module's exported functions,
//! in a SWC that ActionScript links like any other. The class extends
//! `splashcraft.wasm.WasmModule` (`runtime/`), compiled into the same SWC.
//!
//! - The module's memory is a ByteArray, made the application domain's `domainMemory` while an
//!   exported function runs, so loads and stores are AVM2's fast memory instructions.
//! - `i32` is `int`; `f32` and `f64` are `Number`, `f32` results rounded as they are made.
//! - `i64` is two ints, low then high: two arguments, or a return value and `$hi`.
//! - Imported functions are looked up in the object given to the constructor:
//!   `new Module({env: {log: function(x:int):void {…}}})`.
//! - The system interface that C and Rust standard libraries use (WASI, preview 1) is built in:
//!   the class then has a `wasi`, a `splashcraft.wasm.Wasi`, with the program's arguments,
//!   input, output and its files, which are in memory. `module.wasi.run(…)` runs a program.
//!
//! Not read: SIMD, threads, exceptions, garbage collection, 64-bit memory, tail calls, functions
//! returning more than one value, imported memories and tables, tables that change.
//! Not checked, where compilers never rely on it: `INT_MIN / -1`, and an address and its offset
//! that together pass 2^32. The 16 bytes past the memory's end are the class's own (to turn
//! floats into bits): using them is no trap, and doesn't touch the module's memory.

mod asm;
mod func;
mod module;
mod runtime;
mod source;

pub use source::{Source, class_name, example, source_of};
use std::fmt;

/// Why a module can't be converted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<wasmparser::BinaryReaderError> for Error {
    fn from(e: wasmparser::BinaryReaderError) -> Error {
        Error(format!("not a valid WebAssembly module: {e}"))
    }
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

pub(crate) fn unsupported<T>(what: impl fmt::Display) -> Result<T> {
    Err(Error(format!("not supported: {what}")))
}

/// A converted module.
#[derive(Clone, Debug)]
pub struct Converted {
    /// The class's own ABC block, without the classes it extends and uses.
    pub abc: Vec<u8>,
    /// All of them as a SWC.
    pub swc: Vec<u8>,
    /// The class's public members, as ActionScript declares them.
    pub api: Vec<String>,
    /// The functions to be given to the constructor (`module.name`).
    pub imports: Vec<String>,
    /// Whether it uses the system interface, WASI, and so has the property `wasi`.
    pub wasi: bool,
}

/// Converts a module to the class `class` (dotted, `my.pkg.Name`).
pub fn convert(wasm: &[u8], class: &str) -> std::result::Result<Converted, Error> {
    let ok = |s: &str| {
        let mut c = s.chars();
        c.next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
            && c.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    };
    if !class.split('.').all(ok) {
        return Err(Error(format!("not a class name: {class}")));
    }
    let (package, name) = class.rsplit_once('.').unwrap_or(("", class));
    let out = module::convert(wasm, package, name)?;
    let def = |p: &str, n: &str| {
        if p.is_empty() {
            n.to_string()
        } else {
            format!("{p}:{n}")
        }
    };
    let mut scripts = runtime::scripts(out.wasi)?;
    let base = if out.wasi {
        runtime::WASI_BASE
    } else {
        runtime::BASE
    };
    scripts.push(playerglobal::build::ScriptOut {
        name: class.replace('.', "/"),
        defs: vec![def(package, name)],
        deps: vec![(def(runtime::PACKAGE, base), 'i')],
        abc: out.abc.clone(),
    });
    Ok(Converted {
        swc: playerglobal::build::write_swc(&scripts, &[]),
        abc: out.abc,
        api: out.api,
        imports: out.imports,
        wasi: out.wasi,
    })
}
