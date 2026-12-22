//! Diagnostics: what the compiler reports, and where.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
}

/// A stable identifier for each kind of diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code {
    /// A generic syntax error.
    Syntax,
    UnterminatedString,
    /// An `#include` file was not found.
    IncludeNotFound,
    /// A malformed or unknown directive.
    Directive,
    /// A handler (`on`, `onClipEvent`) in the wrong place, or an unknown event or key.
    Handler,
    /// A class or interface could not be loaded.
    ClassNotFound,
    /// Type mismatch.
    TypeMismatch,
    /// A member that a class does not have.
    NoSuchMember,
    /// Something the target SWF version or profile can't express.
    Version,
    /// Any other semantic error.
    Semantic,
    /// Class definition problems (wrong file, duplicate, cycles, ...).
    ClassDefinition,
    /// Something the compiler doesn't support yet.
    Unsupported,
    /// A block or function longer than the format can say.
    TooLong,
    /// Reading a source failed.
    Io,
}

/// A location in a source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// The file name: a class file's path, or a unit's `file`.
    pub file: String,
    /// Byte offsets into the file's text.
    pub start: usize,
    pub end: usize,
    /// 1-based line.
    pub line: usize,
    /// 0-based byte column.
    pub column: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: Code,
    /// The message, worded as legacy 5.5 words it where known.
    pub message: String,
    pub span: Option<Span>,
    /// The unit the diagnostic belongs to (`Unit::id`), if any.
    pub unit: Option<String>,
    /// The message as a one-line compiler output (`file:line: message`). Kept for
    /// compatibility with callers of the MTASC port; it is not MTASC's wording.
    pub mtasc_text: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.mtasc_text)
    }
}

/// What a `Listener` sees while a compilation runs.
#[derive(Debug)]
pub enum Event<'a> {
    Diagnostic(&'a Diagnostic),
    Log(&'a str),
}

/// Receives diagnostics and log lines as they are produced.
pub trait Listener {
    fn event(&mut self, event: Event<'_>);
}

/// A source position inside the compiler: file index and byte offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Pos {
    pub file: u32,
    pub offset: u32,
}

/// The texts of the files loaded during one compilation, for turning positions into lines.
#[derive(Default, Debug)]
pub struct SourceMap {
    pub files: Vec<SourceFile>,
}

#[derive(Debug)]
pub struct SourceFile {
    pub name: String,
    pub text: String,
    line_starts: Vec<usize>,
}

impl SourceFile {
    pub fn new(name: String, text: String) -> Self {
        let b = text.as_bytes();
        let mut line_starts = vec![0];
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'\r' => {
                    if b.get(i + 1) == Some(&b'\n') {
                        i += 1;
                    }
                    line_starts.push(i + 1);
                }
                b'\n' => line_starts.push(i + 1),
                _ => {}
            }
            i += 1;
        }
        SourceFile {
            name,
            text,
            line_starts,
        }
    }

    /// 1-based line and 0-based column of a byte offset.
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let l = match self.line_starts.binary_search(&offset) {
            Ok(l) => l,
            Err(l) => l - 1,
        };
        (l + 1, offset - self.line_starts[l])
    }
}

impl SourceMap {
    pub fn add(&mut self, name: String, text: String) -> u32 {
        self.files.push(SourceFile::new(name, text));
        (self.files.len() - 1) as u32
    }

    pub fn span(&self, pos: Pos, end: u32) -> Option<Span> {
        let f = self.files.get(pos.file as usize)?;
        let (line, column) = f.line_col(pos.offset as usize);
        Some(Span {
            file: f.name.clone(),
            start: pos.offset as usize,
            end: end.max(pos.offset) as usize,
            line,
            column,
        })
    }
}

/// Collects the diagnostics of one compilation and forwards them to the listener.
pub struct Reporter<'l> {
    pub diagnostics: Vec<Diagnostic>,
    pub listener: Option<&'l mut dyn Listener>,
    pub unit: Option<String>,
}

impl std::fmt::Debug for Reporter<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reporter")
            .field("diagnostics", &self.diagnostics)
            .field("listener", &self.listener.is_some())
            .field("unit", &self.unit)
            .finish()
    }
}

impl<'l> Reporter<'l> {
    pub fn new(listener: Option<&'l mut dyn Listener>) -> Self {
        Reporter {
            diagnostics: Vec::new(),
            listener,
            unit: None,
        }
    }

    pub fn report(
        &mut self,
        sm: &SourceMap,
        severity: Severity,
        code: Code,
        message: String,
        at: Option<(Pos, u32)>,
    ) {
        let span = at.and_then(|(p, e)| sm.span(p, e));
        let kind = match severity {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
        };
        let mtasc_text = match &span {
            Some(s) => format!("{}:{}: {kind}: {message}", s.file, s.line),
            None => format!("{kind}: {message}"),
        };
        let d = Diagnostic {
            severity,
            code,
            message,
            span,
            unit: self.unit.clone(),
            mtasc_text,
        };
        if let Some(l) = self.listener.as_deref_mut() {
            l.event(Event::Diagnostic(&d));
        }
        self.diagnostics.push(d);
    }

    pub fn log(&mut self, line: &str) {
        if let Some(l) = self.listener.as_deref_mut() {
            l.event(Event::Log(line));
        }
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }
}

/// An error with a position, used inside the front end.
#[derive(Clone, Debug)]
pub struct Error {
    pub code: Code,
    pub msg: String,
    pub pos: Pos,
    pub end: u32,
}

impl Error {
    pub fn new(code: Code, msg: impl Into<String>, pos: Pos) -> Self {
        Error {
            code,
            msg: msg.into(),
            pos,
            end: pos.offset,
        }
    }
}
