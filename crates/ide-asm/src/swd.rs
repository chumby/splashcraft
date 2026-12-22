//! SWD debug files (written beside an ActionScript 1.0/2.0 movie published with Permit
//! debugging): their scripts and where each line's code starts, for source comments.
//!
//! `FWD`, a version byte, then records, each starting with a u32 type: 0 a script (u32
//! module, u32 kind, its name and text, each ending in a zero); 1 a line (u32 module, u32
//! line, u32 offset of the line's first action in the uncompressed SWF); 2 a breakpoint (two
//! u16s); 3 the movie's debug ID (16 bytes); 5 register names (u32 offset, u8 count, then a
//! register and a name for each).

use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Swd {
    /// Each script by its module number: (name, text).
    pub scripts: HashMap<u32, (String, String)>,
    /// (offset in the uncompressed SWF, module, line).
    pub lines: Vec<(usize, u32, u32)>,
}

/// Reads an SWD; `None` if it isn't one. Records after one it doesn't know are dropped.
pub fn read(b: &[u8]) -> Option<Swd> {
    if b.get(..3)? != b"FWD" {
        return None;
    }
    let mut i = 4;
    let u32_at =
        |i: usize| -> Option<u32> { Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?)) };
    let cstr = |i: &mut usize| -> Option<String> {
        let n = b.get(*i..)?.iter().position(|&c| c == 0)?;
        let s = String::from_utf8_lossy(&b[*i..*i + n]).into_owned();
        *i += n + 1;
        Some(s)
    };
    let mut out = Swd::default();
    while i + 4 <= b.len() {
        let Some(t) = u32_at(i) else { break };
        i += 4;
        let ok = (|| -> Option<()> {
            match t {
                0 => {
                    let module = u32_at(i)?;
                    i += 8;
                    let name = cstr(&mut i)?;
                    let text = cstr(&mut i)?;
                    out.scripts.insert(module, (name, text));
                }
                1 => {
                    let (m, l, o) = (u32_at(i)?, u32_at(i + 4)?, u32_at(i + 8)?);
                    i += 12;
                    out.lines.push((o as usize, m, l));
                }
                2 => i += 4,
                3 => i += 16,
                5 => {
                    i += 4;
                    let n = *b.get(i)?;
                    i += 1;
                    for _ in 0..n {
                        i += 1;
                        cstr(&mut i)?;
                    }
                }
                _ => return None,
            }
            (i <= b.len()).then_some(())
        })();
        if ok.is_none() {
            break;
        }
    }
    Some(out)
}

impl Swd {
    /// The text of line `n` (1-based) of the script `module`.
    pub fn line_text(&self, module: u32, n: u32) -> Option<&str> {
        let (_, text) = self.scripts.get(&module)?;
        nth_line(text, n)
    }
}

/// Line `n` (1-based) of `text`, lines ending in LF, CR or CRLF.
pub fn nth_line(text: &str, n: u32) -> Option<&str> {
    let mut rest = text;
    let mut k = 1;
    loop {
        let end = rest.find(['\n', '\r']);
        if k == n {
            return Some(&rest[..end.unwrap_or(rest.len())]);
        }
        let e = end?;
        let skip = if rest[e..].starts_with("\r\n") { 2 } else { 1 };
        rest = &rest[e + skip..];
        k += 1;
    }
}
