//! The tokens both assembly languages are written in, and string and number spelling shared by
//! the disassemblers and the assembler.
//!
//! A line holds one statement; `;` starts a comment that runs to the end of the line. Strings
//! are in double quotes: their text is UTF-8, and `\xNN` always stands for the one byte `NN`
//! (bytes that aren't UTF-8 are written that way, so a string comes back byte for byte).

use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Tok {
    /// A name: letters, digits, `_`, `.` and `$` (starting with a letter, `_`, `.` or `$`).
    Ident(String),
    /// A number as written (`12`, `-1.5e3`, `0x1f`).
    Num(String),
    Str(Vec<u8>),
    /// One of `( ) , { } = : [ ] < > | @ * #`.
    Punct(char),
}

/// An error with the 1-based line it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

pub fn err<T>(line: usize, message: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        line,
        message: message.into(),
    })
}

/// The tokens of one line (comments dropped).
pub fn tokens(line: &str, n: usize) -> Result<Vec<Tok>, Error> {
    let b = line.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c == b';' {
            break;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'"' {
            i += 1;
            let mut s = Vec::new();
            loop {
                let Some(&c) = b.get(i) else {
                    return err(n, "string without its closing quote");
                };
                i += 1;
                match c {
                    b'"' => break,
                    b'\\' => {
                        let Some(&e) = b.get(i) else {
                            return err(n, "string without its closing quote");
                        };
                        i += 1;
                        match e {
                            b'n' => s.push(b'\n'),
                            b'r' => s.push(b'\r'),
                            b't' => s.push(b'\t'),
                            b'"' => s.push(b'"'),
                            b'\\' => s.push(b'\\'),
                            b'x' => {
                                let h = line.get(i..i + 2).unwrap_or("");
                                let Ok(v) = u8::from_str_radix(h, 16) else {
                                    return err(n, "\\x needs two hex digits");
                                };
                                s.push(v);
                                i += 2;
                            }
                            _ => return err(n, format!("unknown escape \\{}", e as char)),
                        }
                    }
                    c => s.push(c),
                }
            }
            out.push(Tok::Str(s));
            continue;
        }
        let num_start = c.is_ascii_digit()
            || (matches!(c, b'-' | b'+') && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()));
        if num_start {
            let s = i;
            i += 1;
            while i < b.len() {
                let d = b[i];
                let exp_sign = matches!(d, b'-' | b'+')
                    && matches!(b[i - 1], b'e' | b'E')
                    && !line[s..i].starts_with("0x");
                if d.is_ascii_alphanumeric() || d == b'.' || exp_sign {
                    i += 1;
                } else {
                    break;
                }
            }
            out.push(Tok::Num(line[s..i].to_owned()));
            continue;
        }
        if c.is_ascii_alphabetic() || matches!(c, b'_' | b'.' | b'$') || c >= 0x80 {
            let s = i;
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || matches!(b[i], b'_' | b'.' | b'$')
                    || b[i] >= 0x80)
            {
                i += 1;
            }
            out.push(Tok::Ident(line[s..i].to_owned()));
            continue;
        }
        if b"(),{}=:[]<>|@*#-".contains(&c) {
            out.push(Tok::Punct(c as char));
            i += 1;
            continue;
        }
        return err(
            n,
            format!("unexpected '{}'", line[i..].chars().next().unwrap_or('?')),
        );
    }
    Ok(out)
}

/// A cursor over one line's tokens.
#[derive(Debug)]
pub struct Line<'a> {
    pub toks: &'a [Tok],
    pub pos: usize,
    pub n: usize,
}

impl<'a> Line<'a> {
    pub fn new(toks: &'a [Tok], n: usize) -> Self {
        Line { toks, pos: 0, n }
    }

    pub fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.pos)
    }

    pub fn peek_at(&self, k: usize) -> Option<&'a Tok> {
        self.toks.get(self.pos + k)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&'a Tok> {
        let t = self.toks.get(self.pos);
        self.pos += 1;
        t
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.toks.len()
    }

    pub fn err<T>(&self, message: impl Into<String>) -> Result<T, Error> {
        err(self.n, message)
    }

    pub fn end(&self) -> Result<(), Error> {
        match self.peek() {
            None => Ok(()),
            Some(t) => self.err(format!("unexpected {} at the end of the line", show(t))),
        }
    }

    /// Takes `c` if it is next.
    pub fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Punct(c)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    pub fn expect(&mut self, c: char) -> Result<(), Error> {
        if self.eat(c) {
            Ok(())
        } else {
            self.err(format!("'{c}' expected"))
        }
    }

    /// Takes the name `w` if it is next.
    pub fn eat_word(&mut self, w: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(s)) if s == w) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    pub fn ident(&mut self) -> Result<&'a str, Error> {
        match self.next() {
            Some(Tok::Ident(s)) => Ok(s),
            t => self.err(format!(
                "a name expected, not {}",
                t.map_or("the end".into(), show)
            )),
        }
    }

    pub fn string(&mut self) -> Result<&'a [u8], Error> {
        match self.next() {
            Some(Tok::Str(s)) => Ok(s),
            t => self.err(format!(
                "a string expected, not {}",
                t.map_or("the end".into(), show)
            )),
        }
    }

    pub fn num(&mut self) -> Result<&'a str, Error> {
        match self.next() {
            Some(Tok::Num(s)) => Ok(s),
            t => self.err(format!(
                "a number expected, not {}",
                t.map_or("the end".into(), show)
            )),
        }
    }

    /// An unsigned integer, decimal or `0x` hex, at most `max`.
    pub fn uint(&mut self, max: u64) -> Result<u64, Error> {
        let s = self.num()?;
        let v = parse_uint(s)
            .ok_or(())
            .or_else(|_| self.err(format!("'{s}' isn't a whole number")))?;
        if v > max {
            return self.err(format!("{v} is more than {max}"));
        }
        Ok(v)
    }

    pub fn int(&mut self, min: i64, max: i64) -> Result<i64, Error> {
        let s = self.num()?;
        let v = parse_int(s)
            .ok_or(())
            .or_else(|_| self.err(format!("'{s}' isn't a whole number")))?;
        if v < min || v > max {
            return self.err(format!("{v} is outside {min} to {max}"));
        }
        Ok(v)
    }

    /// `key=` if the next tokens are that name and `=`.
    pub fn eat_key(&mut self, key: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(s)) if s == key)
            && self.peek_at(1) == Some(&Tok::Punct('='))
        {
            self.pos += 2;
            true
        } else {
            false
        }
    }
}

pub fn show(t: &Tok) -> String {
    match t {
        Tok::Ident(s) | Tok::Num(s) => format!("'{s}'"),
        Tok::Str(s) => quote(s),
        Tok::Punct(c) => format!("'{c}'"),
    }
}

pub fn parse_uint(s: &str) -> Option<u64> {
    if let Some(h) = s.strip_prefix("0x") {
        u64::from_str_radix(h, 16).ok()
    } else {
        s.parse().ok()
    }
}

pub fn parse_int(s: &str) -> Option<i64> {
    if let Some(r) = s.strip_prefix('-') {
        parse_uint(r)
            .and_then(|v| i64::try_from(v).ok())
            .map(|v| -v)
    } else {
        parse_uint(s.strip_prefix('+').unwrap_or(s)).and_then(|v| i64::try_from(v).ok())
    }
}

/// A string in quotes: UTF-8 text as it is, other bytes and control characters as `\xNN`.
pub fn quote(s: &[u8]) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    let mut rest = s;
    while !rest.is_empty() {
        let (good, bad) = match std::str::from_utf8(rest) {
            Ok(t) => (t, &[][..]),
            Err(e) => {
                let (a, b) = rest.split_at(e.valid_up_to());
                (std::str::from_utf8(a).unwrap_or(""), b)
            }
        };
        for c in good.chars() {
            match c {
                '"' => o.push_str("\\\""),
                '\\' => o.push_str("\\\\"),
                '\n' => o.push_str("\\n"),
                '\r' => o.push_str("\\r"),
                '\t' => o.push_str("\\t"),
                c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                    let _ = write!(o, "\\x{:02x}", c as u32);
                }
                c => o.push(c),
            }
        }
        if let Some((&b, more)) = bad.split_first() {
            let _ = write!(o, "\\x{b:02x}");
            rest = more;
        } else {
            rest = &[];
        }
    }
    o.push('"');
    o
}

/// A double as it reads back to the same bits: `1.0`, `-0.0`, `2.5e-8`, `NaN`, `Infinity`;
/// a NaN other than the usual one is `double(0x…)`.
pub fn fmt_f64(d: f64) -> String {
    if d.is_nan() {
        if d.to_bits() == f64::NAN.to_bits() {
            "NaN".into()
        } else {
            format!("double(0x{:016x})", d.to_bits())
        }
    } else if d.is_infinite() {
        if d > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        }
    } else {
        let s = format!("{d:?}");
        if s.contains(['.', 'e', 'E']) {
            s
        } else {
            format!("{s}.0")
        }
    }
}

/// A double written as [`fmt_f64`] writes it, from the line (`double(0x…)` included).
pub fn read_f64(l: &mut Line) -> Result<f64, Error> {
    if l.eat_word("NaN") {
        return Ok(f64::NAN);
    }
    if l.eat_word("Infinity") {
        return Ok(f64::INFINITY);
    }
    if l.peek() == Some(&Tok::Punct('-')) && l.peek_at(1) == Some(&Tok::Ident("Infinity".into())) {
        l.pos += 2;
        return Ok(f64::NEG_INFINITY);
    }
    if l.eat_word("double") {
        l.expect('(')?;
        let v = l.uint(u64::MAX)?;
        l.expect(')')?;
        return Ok(f64::from_bits(v));
    }
    let s = l.num()?;
    s.parse::<f64>()
        .or_else(|_| l.err(format!("'{s}' isn't a number")))
}

/// A number token that is a double rather than an integer.
pub fn is_float_text(s: &str) -> bool {
    !s.starts_with("0x") && s.contains(['.', 'e', 'E'])
}

pub fn hex(b: &[u8]) -> String {
    let mut o = String::with_capacity(b.len() * 2);
    for x in b {
        let _ = write!(o, "{x:02x}");
    }
    o
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Raw bytes, written `hex(0a0b…)`.
pub fn read_hex(l: &mut Line) -> Result<Vec<u8>, Error> {
    if !l.eat_word("hex") {
        return l.err("hex(…) expected");
    }
    l.expect('(')?;
    let mut s = String::new();
    while let Some(t) = l.peek() {
        match t {
            Tok::Num(x) | Tok::Ident(x) => {
                s.push_str(x);
                l.pos += 1;
            }
            _ => break,
        }
    }
    l.expect(')')?;
    unhex(&s)
        .ok_or(())
        .or_else(|_| l.err("hex(…) needs pairs of hex digits"))
}

/// A source line as a comment: `; 12: text`, the text on one line.
pub fn source_comment(out: &mut String, indent: &str, line: u32, text: Option<&str>) {
    let t = text.map(|t| t.trim()).unwrap_or("");
    let t: String = t
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if t.is_empty() {
        let _ = writeln!(out, "{indent}; line {line}");
    } else {
        let _ = writeln!(out, "{indent}; {line}: {t}");
    }
}
