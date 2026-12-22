//! SplashCraft's script services, shared by the Scripts panel and the language server:
//! which language a file is ([`Language::detect`]), its syntax errors ([`check`], from the
//! as2c and as3c parsers that publishing uses), its functions and classes ([`outline`]),
//! and a Language Server Protocol server over TCP ([`server`]) so other editors get the same
//! checks.

pub mod outline;
mod proto;
#[cfg(not(target_arch = "wasm32"))]
pub mod server;

pub use outline::{Symbol, SymbolKind, symbols};
pub use proto::Session;

/// The port the language server listens on unless the preferences say otherwise.
pub const DEFAULT_PORT: u16 = 6016;

/// A script file's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    As2,
    As3,
    /// Server-Side ActionScript (`.asc`): ActionScript 1.0, checked as 2.0 scripts are.
    Asc,
    /// JSFL (`.jsfl`) and other JavaScript: coloured, not checked.
    Jsfl,
    Markdown,
    Text,
    /// ActionScript 1.0/2.0 bytecode assembly (`.avm1`, crate ide-asm): checked by assembling.
    Avm1,
    /// ActionScript 3.0 bytecode assembly (`.avm2`).
    Avm2,
}

impl Language {
    pub const ALL: [Language; 8] = [
        Language::As3,
        Language::As2,
        Language::Asc,
        Language::Jsfl,
        Language::Avm2,
        Language::Avm1,
        Language::Markdown,
        Language::Text,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Language::As2 => "ActionScript 2.0",
            Language::As3 => "ActionScript 3.0",
            Language::Asc => "Server-Side ActionScript",
            Language::Jsfl => "JSFL / JavaScript",
            Language::Markdown => "Markdown",
            Language::Text => "Plain Text",
            Language::Avm1 => "AVM1 Assembly",
            Language::Avm2 => "AVM2 Assembly",
        }
    }

    /// Whether it is code (coloured as ActionScript is).
    pub fn is_code(self) -> bool {
        matches!(
            self,
            Language::As2 | Language::As3 | Language::Asc | Language::Jsfl
        )
    }

    /// Whether [`check`] checks it.
    pub fn is_checked(self) -> bool {
        matches!(
            self,
            Language::As2 | Language::As3 | Language::Asc | Language::Avm1 | Language::Avm2
        )
    }

    /// Bytecode assembly (`.avm1`, `.avm2`).
    pub fn is_assembly(self) -> bool {
        matches!(self, Language::Avm1 | Language::Avm2)
    }

    /// The language of a file named `name` (a path or URI) holding `text`. An `.as` file is
    /// ActionScript 3.0 when its first statement is `package`, else 2.0.
    pub fn detect(name: &str, text: &str) -> Language {
        let ext = name
            .rsplit(['/', '\\'])
            .next()
            .and_then(|f| f.rsplit_once('.'))
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "as" => {
                if first_word(text) == Some("package") {
                    Language::As3
                } else {
                    Language::As2
                }
            }
            "asc" => Language::Asc,
            "jsfl" | "js" => Language::Jsfl,
            "md" | "markdown" => Language::Markdown,
            "avm1" => Language::Avm1,
            "avm2" => Language::Avm2,
            _ => Language::Text,
        }
    }

    /// The language an LSP client names (`languageId`), when it names one of ours
    /// specifically; plain `actionscript` is left to [`Language::detect`].
    pub fn from_lsp_id(id: &str) -> Option<Language> {
        Some(match id.to_ascii_lowercase().as_str() {
            "actionscript2" | "as2" => Language::As2,
            "actionscript3" | "as3" => Language::As3,
            "javascript" | "jsfl" => Language::Jsfl,
            "markdown" => Language::Markdown,
            "plaintext" => Language::Text,
            _ => return None,
        })
    }
}

/// The first word of `text` past white space and comments.
fn first_word(text: &str) -> Option<&str> {
    let mut t = text.trim_start_matches('\u{feff}');
    loop {
        t = t.trim_start();
        if let Some(r) = t.strip_prefix("//") {
            t = r.find('\n').map_or("", |n| &r[n..]);
        } else if let Some(r) = t.strip_prefix("/*") {
            t = r.find("*/").map_or("", |n| &r[n + 2..]);
        } else {
            break;
        }
    }
    let end = t
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(t.len());
    (end > 0).then(|| &t[..end])
}

/// A place in a text: 0-based line and 0-based character (Unicode scalar) column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

/// A syntax error or warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub start: Pos,
    pub end: Pos,
    pub error: bool,
    pub message: String,
}

/// The syntax errors in `text` (a file named `name`) as `lang`. Nothing for the languages
/// that aren't checked.
pub fn check(lang: Language, name: &str, text: &str) -> Vec<Diagnostic> {
    match lang {
        Language::As3 => as3c::check_syntax(name, text)
            .into_iter()
            .map(|d| {
                let start = Pos {
                    line: d.line.saturating_sub(1),
                    col: d.column.saturating_sub(1),
                };
                Diagnostic {
                    start,
                    end: word_end(text, start),
                    error: d.severity == as3c::Severity::Error,
                    message: format!("{}: {}", d.code, d.message),
                }
            })
            .collect(),
        Language::As2 | Language::Asc => {
            // as2c checks a `.as` name as a class file, anything else as a frame script: a
            // file without a class is a script to #include.
            let class = lang == Language::As2 && outline::has_class(text);
            let file = if class { "script.as" } else { "script" };
            as2c::check_syntax(text, file)
                .into_iter()
                .map(|d| {
                    let (start, end) = match &d.span {
                        Some(s) => {
                            let a = pos_of(text, s.start);
                            let b = pos_of(text, s.end);
                            (a, if b > a { b } else { word_end(text, a) })
                        }
                        None => (Pos::default(), Pos::default()),
                    };
                    Diagnostic {
                        start,
                        end,
                        error: d.severity == as2c::diag::Severity::Error,
                        message: d.message,
                    }
                })
                .collect()
        }
        Language::Avm1 | Language::Avm2 => {
            let r = if lang == Language::Avm1 {
                ide_asm::avm1::assemble(text).map(|_| ())
            } else {
                ide_asm::avm2::assemble(text).map(|_| ())
            };
            match r {
                Ok(()) => Vec::new(),
                Err(e) => {
                    let line = e.line.saturating_sub(1) as u32;
                    let len = text
                        .lines()
                        .nth(line as usize)
                        .map_or(0, |l| l.chars().count());
                    vec![Diagnostic {
                        start: Pos { line, col: 0 },
                        end: Pos {
                            line,
                            col: len as u32,
                        },
                        error: true,
                        message: e.message,
                    }]
                }
            }
        }
        _ => Vec::new(),
    }
}

/// The position of byte `at` in `text`.
pub fn pos_of(text: &str, at: usize) -> Pos {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let before = &text[..at];
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map_or(0, |n| n + 1);
    Pos {
        line,
        col: before[start..].chars().count() as u32,
    }
}

/// The byte offset of `p` in `text` (clamped to its line's end and the text's).
pub fn byte_of(text: &str, p: Pos) -> usize {
    let mut start = 0;
    for _ in 0..p.line {
        match text[start..].find('\n') {
            Some(n) => start += n + 1,
            None => return text.len(),
        }
    }
    let line_end = text[start..].find('\n').map_or(text.len(), |n| start + n);
    text[start..line_end]
        .char_indices()
        .nth(p.col as usize)
        .map_or(line_end, |(i, _)| start + i)
}

/// The end of the word at `p` (one character on, past anything else; the line's end at
/// worst).
fn word_end(text: &str, p: Pos) -> Pos {
    let at = byte_of(text, p);
    let rest = &text[at..];
    let line = rest.find('\n').map_or(rest, |n| &rest[..n]);
    let word = line
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
        .count();
    let n = if word > 0 {
        word
    } else {
        usize::from(!line.is_empty())
    };
    Pos {
        line: p.line,
        col: p.col + n as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_languages() {
        assert_eq!(
            Language::detect("a/B.as", "// c\npackage x {}"),
            Language::As3
        );
        assert_eq!(
            Language::detect("B.as", "/* p */ class B {}"),
            Language::As2
        );
        assert_eq!(Language::detect("x.asc", ""), Language::Asc);
        assert_eq!(Language::detect("x.JSFL", ""), Language::Jsfl);
        assert_eq!(Language::detect("README.md", ""), Language::Markdown);
        assert_eq!(Language::detect("notes", ""), Language::Text);
    }

    #[test]
    fn positions_round_trip() {
        let t = "ab\nçd e\n";
        let p = pos_of(t, t.find('e').unwrap());
        assert_eq!(p, Pos { line: 1, col: 3 });
        assert_eq!(byte_of(t, p), t.find('e').unwrap());
        assert_eq!(byte_of(t, Pos { line: 9, col: 0 }), t.len());
    }

    #[test]
    fn checks_as3_and_as2() {
        let ok = "package {\n  public class A {\n    public function f():void {}\n  }\n}\n";
        assert!(check(Language::As3, "A.as", ok).is_empty());
        let bad =
            "package {\n  public class A {\n    public function f():void { var = ; }\n  }\n}\n";
        let d = check(Language::As3, "A.as", bad);
        assert!(!d.is_empty() && d[0].error, "{d:?}");
        assert_eq!(d[0].start.line, 2);

        assert!(check(Language::As2, "B.as", "class B { function f() {} }").is_empty());
        // A script (no class) is checked as one.
        assert!(check(Language::As2, "inc.as", "var x = 1;\ntrace(x);").is_empty());
        let d = check(Language::As2, "inc.as", "var x = ;\n");
        assert!(!d.is_empty() && d[0].error, "{d:?}");
        assert!(check(Language::Markdown, "a.md", "var = ;").is_empty());
    }
}
