//! ActionScript 3 scanner, parser and syntax tree, ported from ASC (the Flex SDK compiler).
//!
//! [`parse`] turns one unit's source into an [`Ast`] plus syntax errors with ASC's codes,
//! messages and positions.

// ASC's names are kept for the error constants, and branch structure follows the Java source
// even where two branches end up identical.
#![allow(non_upper_case_globals, clippy::if_same_then_else, clippy::collapsible_match)]

pub mod ast;
pub mod bridge;
pub mod diag;
pub mod dump;
pub mod errors;
mod factory;
pub mod input;
mod parser;
pub mod scanner;
pub mod token;
mod unicode;

pub use ast::{Ast, Kind, NodeId};
pub use diag::SyntaxError;
pub use factory::{FactoryState, SharedState};
pub use parser::{IncludeResolver, ParseOptions};

/// ASC `Context.getConfigVarCode`: the source ASC parses ahead of every unit to define the
/// `CONFIG::` constants. Each entry is (namespace, name, value as AS3 source).
pub fn config_code(vars: &[(String, String, String)]) -> Option<String> {
    if vars.is_empty() {
        return None;
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut code = String::new();
    for (ns, name, value) in vars {
        if !seen.contains(&ns.as_str()) {
            seen.push(ns);
            code.push_str(&format!("config namespace {ns};\n"));
        }
        code.push_str(&format!("{ns} const {name}={value};\n"));
    }
    Some(code)
}

/// A byte range in one source unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

/// The result of parsing one unit.
#[derive(Debug)]
pub struct Parsed {
    pub ast: Ast,
    /// The `ProgramNode`, or `None` if the parser aborted.
    pub program: Option<NodeId>,
    pub errors: Vec<SyntaxError>,
    /// The source as UTF-16 code units (positions index into this).
    pub text: Vec<u16>,
    /// The scanner mark when parsing ended (what ASC's `cx.input.positionOfMark()` returns to
    /// later passes).
    pub final_mark: i32,
}

/// Parse one unit. `shared` carries the NodeFactory state ASC shares across all units of a
/// compile (function-name counters, known package names); use a fresh one for a syntax check.
pub fn parse(source: &[u8], origin: &str, opts: &ParseOptions, shared: &mut SharedState) -> Parsed {
    let text = input::decode_source(source);
    parse_utf16(text, origin, opts, shared)
}

/// [`parse`] for text that is already decoded.
pub fn parse_str(source: &str, origin: &str, opts: &ParseOptions, shared: &mut SharedState) -> Parsed {
    parse_utf16(source.encode_utf16().collect(), origin, opts, shared)
}

/// [`parse`] into an existing tree, as when ASC parses a unit after its imports were turned
/// into nodes: the new nodes are added to `ast`, which is returned in [`Parsed::ast`].
pub fn parse_into(ast: Ast, source: &[u8], origin: &str, opts: &ParseOptions, shared: &mut SharedState) -> Parsed {
    let text = input::decode_source(source);
    let mut p = parser::Parser::new(text.clone(), origin, opts, shared);
    p.ast = ast;
    let program = p.parse_program();
    let final_mark = p.final_mark();
    let (ast, sink) = p.into_parts();
    Parsed { ast, program, errors: sink.errors, text, final_mark }
}

/// [`parse_into`] continuing a NodeFactory state: ASC's factory is shared by every parser of a
/// compile, so a parse can see state an earlier one (or a factory user, [`bridge`]) left, such
/// as the current package. `f` is updated to the state after the parse.
pub fn parse_into_state(
    ast: Ast,
    source: &[u8],
    origin: &str,
    opts: &ParseOptions,
    shared: &mut SharedState,
    f: &mut factory::FactoryState,
) -> Parsed {
    let text = input::decode_source(source);
    let mut p = parser::Parser::new(text.clone(), origin, opts, shared);
    p.ast = ast;
    p.f = std::mem::take(f);
    let program = p.parse_program();
    let final_mark = p.final_mark();
    *f = std::mem::take(&mut p.f);
    let (ast, sink) = p.into_parts();
    Parsed { ast, program, errors: sink.errors, text, final_mark }
}

fn parse_utf16(text: Vec<u16>, origin: &str, opts: &ParseOptions, shared: &mut SharedState) -> Parsed {
    let mut p = parser::Parser::new(text.clone(), origin, opts, shared);
    let program = p.parse_program();
    let final_mark = p.final_mark();
    let (ast, sink) = p.into_parts();
    Parsed { ast, program, errors: sink.errors, text, final_mark }
}
