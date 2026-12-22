//! Port of ASC's `InputBuffer`: the source text as UTF-16 code units, the scanner cursor, the
//! line map, and the escape-processing copy helpers.
//!
//! Positions are UTF-16 code unit offsets, as in ASC, so line and column numbers match ASC's.

use crate::diag::{Abort, PR};
use crate::unicode::{Cat, category};

#[derive(Clone, Debug)]
pub struct InputBuffer {
    pub text: Vec<u16>,
    /// Scanner cursor: current char + 1.
    pos: usize,
    mark: usize,
    line_map: Option<Vec<usize>>,
    /// False for generated code (CONFIG constants), whose nodes get no position.
    pub report_pos: bool,
}

/// Java's `Character.digit(c, 16)` for the ASCII range.
pub fn hex_digit(c: u16) -> Option<u32> {
    match c {
        0x30..=0x39 => Some((c - 0x30) as u32),
        0x41..=0x46 => Some((c - 0x41 + 10) as u32),
        0x61..=0x66 => Some((c - 0x61 + 10) as u32),
        _ => None,
    }
}

/// Java's `Character.isDefined`.
pub fn is_defined(c: u16) -> bool {
    category(c) != Cat::Cn
}

/// Java's `Character.isJavaIdentifierPart` for a UTF-16 unit.
pub fn is_java_identifier_part(c: u16) -> bool {
    if (0..=8).contains(&c) || (0x0e..=0x1b).contains(&c) || (0x7f..=0x9f).contains(&c) {
        return true;
    }
    matches!(category(c), Cat::Lu | Cat::Ll | Cat::Lt | Cat::Lm | Cat::Lo | Cat::Sc | Cat::Pc | Cat::Nd | Cat::Nl | Cat::Mc | Cat::Mn | Cat::Cf)
}

/// Decode source bytes the way ASC's `InputBuffer.createBuffer` does: a UTF-8 BOM is dropped,
/// a UTF-16 BOM selects UTF-16 (ASC skips three bytes there, which we do too), otherwise UTF-8.
pub fn decode_source(b: &[u8]) -> Vec<u16> {
    if b.len() > 3 && b[0] == 0xef && b[1] == 0xbb && b[2] == 0xbf {
        return String::from_utf8_lossy(&b[3..]).encode_utf16().collect();
    }
    if (b.len() > 3 && b[0] == 0xff && b[1] == 0xfe) || (b.len() >= 2 && b[0] == 0xfe && b[1] == 0xff) {
        // Java's "UTF16" decoder reads a big-endian stream unless it sees a BOM; ASC hands it
        // the bytes after offset 3, so the BOM is gone and the data is read big-endian.
        let rest = if b.len() > 3 { &b[3..] } else { &[][..] };
        return rest.chunks(2).map(|p| if p.len() == 2 { u16::from_be_bytes([p[0], p[1]]) } else { 0xfffd }).collect();
    }
    String::from_utf8_lossy(b).encode_utf16().collect()
}

impl InputBuffer {
    pub fn new(text: Vec<u16>) -> InputBuffer {
        InputBuffer { text, pos: 0, mark: 0, line_map: None, report_pos: true }
    }

    pub fn from_text(s: &str) -> InputBuffer {
        InputBuffer::new(s.encode_utf16().collect())
    }

    pub fn nextchar(&mut self) -> u16 {
        if self.pos >= self.text.len() {
            self.pos = self.text.len() + 1;
            return 0;
        }
        let c = self.text[self.pos];
        self.pos += 1;
        c
    }

    pub fn retract(&mut self) {
        if self.pos > 0 {
            self.pos -= 1;
        }
    }

    pub fn text_mark(&mut self) {
        self.mark = self.pos.saturating_sub(1);
    }

    pub fn text_pos(&self) -> usize {
        self.pos
    }

    pub fn set_text_pos(&mut self, p: usize) {
        self.pos = p;
    }

    /// Set the mark directly (for factory calls made after parsing).
    pub fn set_mark_position(&mut self, mark: i32) {
        self.report_pos = mark >= 0;
        self.mark = mark.max(0) as usize;
    }

    /// Source position of the scanner mark (the start of the last token), or -1 when positions
    /// are not reported.
    pub fn position_of_mark(&self) -> i32 {
        if !self.report_pos {
            return -1;
        }
        self.mark as i32
    }

    /// Unicode class of `c` (which may start a `\uXXXX` escape); advances past the escape if
    /// `advance` is set.
    pub fn nextchar_class(&mut self, c: u16, advance: bool) -> PR<Cat> {
        let mut c = c;
        let mut distance = 0;
        // Java reads text.charAt(textPos) here, which throws at the end of the input.
        if c == b'\\' as u16 && *self.text.get(self.pos).ok_or(Abort)? == b'u' as u16 {
            let mut this_char: u32 = 0;
            let mut y = self.pos + 1;
            while y < self.pos + 5 && y < self.text.len() {
                match hex_digit(self.text[y]) {
                    Some(d) => this_char = (this_char << 4) + d,
                    None => break,
                }
                y += 1;
            }
            if y == self.pos + 5 && is_defined(this_char as u16) {
                c = this_char as u16;
                distance = 5;
            } else {
                distance = 1;
            }
        }
        if advance {
            self.pos += distance;
        }
        Ok(category(c))
    }

    fn build_line_map(&mut self) {
        let src = &self.text;
        let max = src.len();
        let mut lb = Vec::new();
        let mut pos = 0;
        while pos < max {
            lb.push(pos);
            loop {
                let ch = src[pos];
                if ch == b'\r' as u16 || ch == b'\n' as u16 {
                    if ch == b'\r' as u16 && pos + 1 < max && src[pos + 1] == b'\n' as u16 {
                        pos += 2;
                    } else {
                        pos += 1;
                    }
                    break;
                }
                pos += 1;
                if pos >= max {
                    break;
                }
            }
        }
        lb.push(pos);
        self.line_map = Some(lb);
    }

    fn line_map_index(&mut self, src_pos: i32) -> usize {
        if src_pos < 0 {
            return 0;
        }
        if self.line_map.is_none() {
            self.build_line_map();
        }
        let map = self.line_map.as_ref().unwrap();
        let pos = src_pos as usize;
        let (mut low, mut high) = (0i64, map.len() as i64 - 1);
        while low <= high {
            let mid = (low + high) >> 1;
            let mp = map[mid as usize];
            if mp < pos {
                low = mid + 1;
            } else if mp > pos {
                high = mid - 1;
            } else {
                return mid as usize + 1;
            }
        }
        low as usize
    }

    /// 1-based line number of a source position.
    pub fn line(&mut self, src_pos: i32) -> u32 {
        let l = self.line_map_index(src_pos);
        if l == 0 { 1 } else { l as u32 }
    }

    fn line_start(&mut self, src_pos: i32) -> usize {
        let l = self.line_map_index(src_pos).max(1);
        self.line_map.as_ref().map(|m| m.get(l - 1).copied().unwrap_or(0)).unwrap_or(0)
    }

    /// 1-based column of a source position, counted in UTF-16 units (a tab counts as one).
    pub fn col(&mut self, src_pos: i32) -> u32 {
        let start = self.line_start(src_pos) as i64;
        (src_pos as i64 - start + 1) as u32
    }

    /// The text of the line containing `src_pos`.
    pub fn line_text(&mut self, src_pos: i32) -> String {
        let start = self.line_start(src_pos);
        let mut i = start;
        while i < self.text.len() {
            let c = self.text[i];
            if c == 10 || c == 13 || c == 0 || c == 0x2028 || c == 0x2029 {
                break;
            }
            i += 1;
        }
        String::from_utf16_lossy(&self.text[start.min(i)..i])
    }

    /// The scanner cursor is one past the end after reading the end of input; Java's
    /// `substring` then throws.
    fn end(&self) -> PR<usize> {
        if self.pos > self.text.len() || self.mark > self.pos { Err(Abort) } else { Ok(self.pos) }
    }

    pub fn copy(&self) -> PR<Vec<u16>> {
        Ok(self.text[self.mark..self.end()?].to_vec())
    }

    pub fn copy_replace_string_escapes(&self, needs_escape: bool) -> PR<Vec<u16>> {
        let end = self.end()?;
        if needs_escape { escape_string(&self.text, self.mark, end) } else { Ok(self.text[self.mark..end].to_vec()) }
    }

    pub fn copy_replace_unicode_escapes(&self) -> PR<Vec<u16>> {
        escape_unicode(&self.text, self.mark, self.end()?)
    }

    pub fn copy_replace_unicode_escapes_if(&self, needs_escape: bool) -> PR<Vec<u16>> {
        if needs_escape { self.copy_replace_unicode_escapes() } else { self.copy() }
    }

    /// `substringReplaceUnicodeEscapes`; `None` for an empty range.
    pub fn substring_replace_unicode_escapes(&self, begin: usize, end: usize) -> PR<Option<Vec<u16>>> {
        if end <= begin {
            return Ok(None);
        }
        if end > self.text.len() {
            return Err(Abort);
        }
        Ok(Some(escape_unicode(&self.text, begin, end)?))
    }
}

/// Java's `charAt`, which throws past the end.
fn char_at(src: &[u16], i: usize) -> PR<u16> {
    src.get(i).copied().ok_or(Abort)
}

fn read_u_escape(src: &[u16], i: usize, to: usize) -> PR<Option<u16>> {
    let mut this_char: u32 = 0;
    let mut y = i + 2;
    while y < i + 6 && y < to + 1 {
        match hex_digit(char_at(src, y)?) {
            Some(d) => this_char = (this_char << 4) + d,
            None => break,
        }
        y += 1;
    }
    Ok(if y != i + 6 || !is_defined(this_char as u16) { None } else { Some(this_char as u16) })
}

fn escape_unicode(src: &[u16], from: usize, to: usize) -> PR<Vec<u16>> {
    let mut has_u = false;
    for i in from..to {
        if src[i] == b'\\' as u16 && char_at(src, i + 1)? == b'u' as u16 {
            has_u = true;
            break;
        }
    }
    if !has_u {
        return Ok(src[from..to].to_vec());
    }
    let mut buf = Vec::with_capacity(to - from);
    let mut i = from;
    while i < to {
        let mut c = src[i];
        if c == b'\\' as u16 && char_at(src, i + 1)? == b'u' as u16 {
            match read_u_escape(src, i, to)? {
                None => {
                    i += 1;
                    c = src[i];
                }
                Some(ch) => {
                    c = ch;
                    i += 5;
                }
            }
        }
        buf.push(c);
        i += 1;
    }
    Ok(buf)
}

/// ASC's `escapeString`: interpret escapes in a string literal (quotes included in the range).
fn escape_string(src: &[u16], from: usize, to: usize) -> PR<Vec<u16>> {
    if !(from..to).any(|i| src[i] == b'\\' as u16) {
        return Ok(src[from..to].to_vec());
    }
    let at = |i: usize| char_at(src, i);
    let mut buf = Vec::with_capacity(to - from);
    let mut i = from;
    while i < to {
        let mut c = src[i];
        if c == b'\\' as u16 {
            let c2 = at(i + 1)?;
            match c2 {
                0x27 | 0x22 => {
                    // \' and \" : drop the backslash, the quote is copied next iteration
                    i += 1;
                    continue;
                }
                0x0d => {
                    if at(i + 2)? == 0x0a {
                        i += 1;
                    }
                    i += 2;
                    continue;
                }
                0x0a => {
                    i += 2;
                    continue;
                }
                0x5c => {
                    c = 0x5c;
                    i += 1;
                }
                0x75 => match read_u_escape(src, i, to)? {
                    None => {
                        i += 1;
                        c = src[i];
                    }
                    Some(ch) => {
                        c = ch;
                        i += 5;
                    }
                },
                _ => match c2 {
                    0x62 => {
                        c = 8;
                        i += 1;
                    }
                    0x66 => {
                        c = 0x0c;
                        i += 1;
                    }
                    0x6e => {
                        c = 0x0a;
                        i += 1;
                    }
                    0x72 => {
                        c = 0x0d;
                        i += 1;
                    }
                    0x74 => {
                        c = 9;
                        i += 1;
                    }
                    0x76 => {
                        c = 0x0b;
                        i += 1;
                    }
                    0x78 => {
                        let ok = if i + 4 > to {
                            None
                        } else {
                            match hex_digit(at(i + 2)?) {
                                Some(a) => hex_digit(at(i + 3)?).map(|b| (a, b)),
                                None => None,
                            }
                        };
                        match ok {
                            Some((a, b)) => {
                                i += 3;
                                c = ((a << 4) + b) as u16;
                            }
                            _ => {
                                i += 1;
                                c = b'x' as u16;
                            }
                        }
                    }
                    _ => {
                        i += 1;
                        c = at(i)?;
                    }
                },
            }
        }
        buf.push(c);
        i += 1;
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn string_escapes() {
        let s = u(r#""a\tb\x41B\q\'""#);
        assert_eq!(String::from_utf16_lossy(&escape_string(&s, 0, s.len()).unwrap()), "\"a\tbAB".to_string() + "q'\"");
    }

    #[test]
    fn lines_and_columns() {
        let mut b = InputBuffer::from_text("ab\r\ncd\n\tx");
        assert_eq!((b.line(0), b.col(0)), (1, 1));
        assert_eq!((b.line(4), b.col(4)), (2, 1));
        assert_eq!((b.line(8), b.col(8)), (3, 2));
        assert_eq!(b.line_text(5), "cd");
    }
}
