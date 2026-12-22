//! Tokenizer for ActionScript 1 and 2 source text.

use crate::diag::Code;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    /// A numeric literal: its value and its source text.
    Num(f64, String),
    Str(String),
    Punct(&'static str),
    /// `#name rest-of-line`; the rest is trimmed.
    Directive(String, String),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    /// Byte offsets into the source.
    pub start: u32,
    pub end: u32,
    /// A line break comes between the previous token and this one.
    pub nl_before: bool,
}

#[derive(Clone, Debug)]
pub struct LexError {
    pub code: Code,
    pub msg: String,
    pub pos: u32,
}

const PUNCTS: &[&str] = &[
    ">>>=", "===", "!==", ">>>", "<<=", ">>=", "==", "!=", "<=", ">=", "&&", "||", "++", "--",
    "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "{", "}", "(", ")", "[", "]", ";",
    ",", ".", "?", ":", "~", "!", "+", "-", "*", "/", "%", "&", "|", "^", "<", ">", "=", "@",
];

pub fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}

pub fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Tokenizes a whole source. Comments are skipped.
pub fn tokenize(src: &str) -> Result<Vec<Token>, LexError> {
    let b = src.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    let mut nl = true;
    while i < b.len() {
        let c = b[i];
        // Whitespace and line breaks.
        if c == b'\n' || c == b'\r' {
            nl = true;
            i += 1;
            continue;
        }
        if c == b' ' || c == b'\t' || c == 0x0b || c == 0x0c {
            i += 1;
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        if ch == '\u{feff}'
            || ch == '\u{a0}'
            || ch == '\u{2028}'
            || ch == '\u{2029}'
            || ch == '\u{3000}'
        {
            i += ch.len_utf8();
            continue;
        }
        // Comments.
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            let s = i;
            i += 2;
            loop {
                if i + 1 >= b.len() {
                    return Err(LexError {
                        code: Code::Syntax,
                        msg: "Unterminated comment".into(),
                        pos: s as u32,
                    });
                }
                if b[i] == b'*' && b[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                if b[i] == b'\n' || b[i] == b'\r' {
                    nl = true;
                }
                i += 1;
            }
            continue;
        }
        let start = i;
        let tok = if c == b'#' {
            // Directive: name and the rest of the line.
            i += 1;
            let ns = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let name = src[ns..i].to_string();
            let rs = i;
            while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
                i += 1;
            }
            Tok::Directive(name, src[rs..i].trim().to_string())
        } else if c == b'"' || c == b'\'' {
            let (s, n) = lex_string(src, i)?;
            i = n;
            Tok::Str(s)
        } else if c.is_ascii_digit()
            || (c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            let (v, n) = lex_number(b, i);
            let raw = src[i..n].to_string();
            i = n;
            Tok::Num(v, raw)
        } else if is_ident_start(ch) {
            let mut j = i;
            for c in src[i..].chars() {
                if is_ident_char(c) {
                    j += c.len_utf8();
                } else {
                    break;
                }
            }
            let s = src[i..j].to_string();
            i = j;
            Tok::Ident(s)
        } else {
            let mut found = None;
            for p in PUNCTS {
                if b[i..].starts_with(p.as_bytes()) {
                    found = Some(*p);
                    break;
                }
            }
            match found {
                Some(p) => {
                    i += p.len();
                    Tok::Punct(p)
                }
                None => {
                    return Err(LexError {
                        code: Code::Syntax,
                        msg: "Syntax error.".into(),
                        pos: i as u32,
                    });
                }
            }
        };
        out.push(Token {
            tok,
            start: start as u32,
            end: i as u32,
            nl_before: nl,
        });
        nl = false;
    }
    out.push(Token {
        tok: Tok::Eof,
        start: b.len() as u32,
        end: b.len() as u32,
        nl_before: nl,
    });
    Ok(out)
}

fn lex_string(src: &str, start: usize) -> Result<(String, usize), LexError> {
    let b = src.as_bytes();
    let q = b[start];
    let mut i = start + 1;
    let mut s = String::new();
    let unterminated = || LexError {
        code: Code::UnterminatedString,
        msg: "String literal was not properly terminated".into(),
        pos: start as u32,
    };
    loop {
        if i >= b.len() || b[i] == b'\n' || b[i] == b'\r' {
            return Err(unterminated());
        }
        let c = b[i];
        if c == q {
            i += 1;
            break;
        }
        if c == b'\\' {
            i += 1;
            if i >= b.len() {
                return Err(unterminated());
            }
            let e = b[i];
            i += 1;
            match e {
                b'n' => s.push('\n'),
                b'r' => s.push('\r'),
                b't' => s.push('\t'),
                b'b' => s.push('\u{8}'),
                b'f' => s.push('\u{c}'),
                b'v' => s.push('\u{b}'),
                b'x' | b'u' => {
                    let n = if e == b'x' { 2 } else { 4 };
                    let h = src
                        .get(i..i + n)
                        .filter(|h| h.bytes().all(|d| d.is_ascii_hexdigit()));
                    match h
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .and_then(char::from_u32)
                    {
                        Some(ch) => {
                            s.push(ch);
                            i += n;
                        }
                        None => s.push(e as char),
                    }
                }
                b'0'..=b'7' => {
                    // Octal escape.
                    let mut v = (e - b'0') as u32;
                    let mut k = 0;
                    while k < 2 && i < b.len() && (b'0'..=b'7').contains(&b[i]) {
                        v = v * 8 + (b[i] - b'0') as u32;
                        i += 1;
                        k += 1;
                    }
                    s.push(char::from_u32(v).unwrap_or('\0'));
                }
                b'\n' | b'\r' => return Err(unterminated()),
                _ => {
                    // Any other character stands for itself.
                    let ch = src[i - 1..].chars().next().unwrap();
                    s.push(ch);
                    i += ch.len_utf8() - 1;
                }
            }
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        s.push(ch);
        i += ch.len_utf8();
    }
    Ok((s, i))
}

fn lex_number(b: &[u8], start: usize) -> (f64, usize) {
    let mut i = start;
    if b[i] == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X')) {
        i += 2;
        let s = i;
        while i < b.len() && b[i].is_ascii_hexdigit() {
            i += 1;
        }
        // Hex literals wrap to 32 bits (unsigned).
        let mut v: u64 = 0;
        for &d in &b[s..i] {
            v = (v << 4 | (d as char).to_digit(16).unwrap() as u64) & 0xFFFF_FFFF;
        }
        return (v as f64, i);
    }
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_end = i;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    let text = std::str::from_utf8(&b[start..i]).unwrap();
    // A leading zero makes an integer literal octal when all its digits are octal.
    if int_end == i
        && text.len() > 1
        && text.starts_with('0')
        && text.bytes().all(|d| (b'0'..=b'7').contains(&d))
    {
        let mut v = 0f64;
        for d in text.bytes() {
            v = v * 8.0 + (d - b'0') as f64;
        }
        return (v, i);
    }
    (text.parse::<f64>().unwrap_or(0.0), i)
}
