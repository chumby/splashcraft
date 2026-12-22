//! A file's functions and classes, found by scanning its words (comments and strings
//! skipped), so a file with syntax errors still has an outline: `function name(`,
//! `function get name(` / `set`, ActionScript 1.0/2.0's `a.b = function (`, `class` and
//! `interface`; a Markdown file's headings.

use crate::{Language, Pos, pos_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Getter,
    Setter,
    Class,
    Interface,
    Heading,
}

/// One function, class or heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// The name's byte range in the text.
    pub start: usize,
    pub end: usize,
    /// Where the name is.
    pub pos: Pos,
}

impl Symbol {
    /// The name as a list shows it (`get width`).
    pub fn label(&self) -> String {
        match self.kind {
            SymbolKind::Getter => format!("get {}", self.name),
            SymbolKind::Setter => format!("set {}", self.name),
            _ => self.name.clone(),
        }
    }

    pub fn is_function(&self) -> bool {
        matches!(
            self.kind,
            SymbolKind::Function | SymbolKind::Getter | SymbolKind::Setter
        )
    }
}

/// A word or punctuation mark, with its byte range.
#[derive(Debug, Clone, Copy)]
struct Tok<'a> {
    text: &'a str,
    start: usize,
}

/// The words and marks of `text`, comments, strings and white space left out.
fn tokens(text: &str) -> Vec<Tok<'_>> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            i = text[i..].find('\n').map_or(b.len(), |n| i + n);
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i = text[i + 2..].find("*/").map_or(b.len(), |n| i + 2 + n + 2);
        } else if c == b'"' || c == b'\'' {
            let mut j = i + 1;
            while j < b.len() && b[j] != c && b[j] != b'\n' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            i = (j + 1).min(b.len());
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80 {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || matches!(b[j], b'_' | b'$'))
                || j < b.len() && b[j] >= 0x80
            {
                j += 1;
            }
            while !text.is_char_boundary(j) {
                j += 1;
            }
            out.push(Tok {
                text: &text[i..j],
                start: i,
            });
            i = j;
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else {
            let n = text[i..].chars().next().map_or(1, char::len_utf8);
            out.push(Tok {
                text: &text[i..i + n],
                start: i,
            });
            i += n;
        }
    }
    out
}

fn is_ident(t: &str) -> bool {
    t.chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
}

/// Whether `text` defines a class or interface (an ActionScript 2.0 class file).
pub fn has_class(text: &str) -> bool {
    symbols(text, Language::As2)
        .iter()
        .any(|s| matches!(s.kind, SymbolKind::Class | SymbolKind::Interface))
}

/// The symbols of `text` as `lang`, in file order.
pub fn symbols(text: &str, lang: Language) -> Vec<Symbol> {
    match lang {
        Language::Markdown => headings(text),
        Language::Text => Vec::new(),
        _ => code_symbols(text),
    }
}

fn code_symbols(text: &str) -> Vec<Symbol> {
    let t = tokens(text);
    let mut out = Vec::new();
    let mk = |name: String, kind, start: usize, end: usize| Symbol {
        pos: pos_of(text, start),
        name,
        kind,
        start,
        end,
    };
    let mut i = 0;
    while i < t.len() {
        let w = t[i].text;
        // `a.b` and the index after it.
        let dotted = |mut k: usize| {
            let (s, mut e) = (t[k].start, t[k].start + t[k].text.len());
            while k + 2 < t.len() && t[k + 1].text == "." && is_ident(t[k + 2].text) {
                k += 2;
                e = t[k].start + t[k].text.len();
            }
            (s, e, k)
        };
        match w {
            "function" if i + 1 < t.len() => {
                let mut k = i + 1;
                let mut kind = SymbolKind::Function;
                if matches!(t[k].text, "get" | "set") && k + 1 < t.len() && is_ident(t[k + 1].text)
                {
                    kind = if t[k].text == "get" {
                        SymbolKind::Getter
                    } else {
                        SymbolKind::Setter
                    };
                    k += 1;
                }
                if is_ident(t[k].text) && t.get(k + 1).is_some_and(|n| n.text == "(") {
                    let s = t[k].start;
                    out.push(mk(t[k].text.to_owned(), kind, s, s + t[k].text.len()));
                    i = k + 1;
                    continue;
                }
            }
            "class" | "interface" if i + 1 < t.len() && is_ident(t[i + 1].text) => {
                let (s, e, k) = dotted(i + 1);
                let kind = if w == "class" {
                    SymbolKind::Class
                } else {
                    SymbolKind::Interface
                };
                out.push(mk(text[s..e].to_owned(), kind, s, e));
                i = k + 1;
                continue;
            }
            _ if is_ident(w) && !is_keyword(w) => {
                // `name = function (` and `a.b.c = function (`, not after a dot.
                let after_dot = i > 0 && t[i - 1].text == ".";
                let (s, e, k) = dotted(i);
                if !after_dot
                    && t.get(k + 1).is_some_and(|n| n.text == "=")
                    && t.get(k + 2).is_some_and(|n| n.text != "=")
                    && t.get(k + 2).is_some_and(|n| n.text == "function")
                    && t.get(k + 3).is_some_and(|n| n.text == "(")
                {
                    out.push(mk(text[s..e].to_owned(), SymbolKind::Function, s, e));
                    i = k + 4;
                    continue;
                }
                i = k + 1;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn is_keyword(w: &str) -> bool {
    matches!(
        w,
        "var" | "const" | "return" | "new" | "if" | "else" | "while" | "for" | "do" | "in"
    )
}

/// A Markdown file's `#` headings (outside fenced code).
fn headings(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let l = line.trim_end_matches(['\n', '\r']);
        let t = l.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced && t.starts_with('#') && l.len() - t.len() < 4 {
            let level = t.chars().take_while(|c| *c == '#').count();
            let title = t[level..].trim().trim_end_matches('#').trim();
            if level <= 6 && !title.is_empty() && t[level..].starts_with([' ', '\t']) {
                let start = at + (l.len() - t.len());
                out.push(Symbol {
                    name: format!("{}{title}", "  ".repeat(level - 1)),
                    kind: SymbolKind::Heading,
                    start,
                    end: at + l.len(),
                    pos: pos_of(text, start),
                });
            }
        }
        at += line.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str, lang: Language) -> Vec<String> {
        symbols(text, lang).iter().map(Symbol::label).collect()
    }

    #[test]
    fn as3_outline() {
        let t = "package a {\n// function no()\npublic class B extends C {\n\
                 public function B() { var f = function(x) {}; }\n\
                 public function get width():Number { return 1; }\n\
                 public function set width(v:Number):void {}\n\
                 private function \"s\"() {}\n\
                 protected function draw(g:Graphics):void {}\n}}";
        assert_eq!(
            names(t, Language::As3),
            ["B", "B", "f", "get width", "set width", "draw"]
        );
        let s = &symbols(t, Language::As3)[5];
        assert_eq!(&t[s.start..s.end], "draw");
        assert_eq!(s.pos.line, 7);
    }

    #[test]
    fn as2_outline() {
        let t = "btn.onRelease = function () { trace('x = function(') };\n\
                 function go(n) {}\nvar f = function () {};\nx.y == function () {};\n\
                 this.z.onEnterFrame = function() {}";
        assert_eq!(
            names(t, Language::As2),
            ["btn.onRelease", "go", "f", "this.z.onEnterFrame"]
        );
        assert!(has_class("/* c */ class a.B { }"));
        assert!(!has_class("var classy = 1;"));
    }

    #[test]
    fn markdown_headings() {
        let t = "# Top\ntext\n## Sub ##\n```\n# not\n```\n#nospace\n";
        assert_eq!(names(t, Language::Markdown), ["Top", "  Sub"]);
    }
}
