//! MFC `CArchive` primitives for the binary FLA streams: a little-endian reader, MFC
//! `CString`s and the object table that class and object tags refer to.
//!
//! Object tags (u16), per MFC `CArchive::ReadClass`:
//! - `0x0000`: null object (also ends a children list);
//! - `0xFFFF`: a new class (u16 schema, u16 name length, the ASCII name), then the new
//!   object's body;
//! - `0x8000 | i`: a new object of the class at table index `i`, then its body;
//! - `i` (below `0x7FFF`): a reference to an object already read; no body;
//! - `0x7FFF` then u32: the same for big indices (bit 31 marks a class).
//!
//! The table is 1-based; a new class takes two slots (the class, then its object), a new
//! object of a known class one (fla-viewer's fix to fla-decoder).

/// Why a walk stopped: the position, the reason and the classes being read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub at: usize,
    pub reason: String,
    /// Enclosing classes, outermost first.
    pub inside: Vec<String>,
}

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at {:#x}", self.reason, self.at)?;
        if !self.inside.is_empty() {
            write!(f, " in {}", self.inside.join("/"))?;
        }
        Ok(())
    }
}

pub type Result<T> = std::result::Result<T, Stop>;

/// A cursor over a stream's bytes.
#[derive(Debug)]
pub struct Reader<'a> {
    pub b: &'a [u8],
    pub p: usize,
    /// Classes being read (for [`Stop::inside`]).
    pub stack: Vec<String>,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Reader {
            b,
            p: 0,
            stack: Vec::new(),
        }
    }

    /// A stop here.
    pub fn stop<T>(&self, reason: impl Into<String>) -> Result<T> {
        Err(Stop {
            at: self.p,
            reason: reason.into(),
            inside: self.stack.clone(),
        })
    }

    pub fn raw(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.p + n > self.b.len() {
            return self.stop(format!("end of data (need {n})"));
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }

    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.raw(n).map(|_| ())
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.raw(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        let s = self.raw(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    pub fn s16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }

    pub fn u32(&mut self) -> Result<u32> {
        let s = self.raw(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    pub fn s32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }

    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    /// An MFC `CString`: a u8 length and ANSI bytes, or `FF FE FF` and a UTF-16 length
    /// (u8, `FF` + u16, `FF FF` + u32), or `FF` + u16 / `FF FF FF` + u32 ANSI lengths.
    pub fn cstr(&mut self) -> Result<String> {
        let n = self.u8()?;
        if n < 0xFF {
            return Ok(latin1(self.raw(n as usize)?));
        }
        let w = self.u16()?;
        if w == 0xFFFE {
            let mut n = self.u8()? as usize;
            if n == 0xFF {
                n = self.u16()? as usize;
                if n == 0xFFFF {
                    n = self.u32()? as usize;
                }
            }
            return Ok(utf16(self.raw(2 * n)?));
        }
        if w == 0xFFFF {
            let n = self.u32()? as usize;
            return Ok(latin1(self.raw(n)?));
        }
        Ok(latin1(self.raw(w as usize)?))
    }
}

pub fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| char::from(c)).collect()
}

pub fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16_lossy(&units)
}

/// What an object tag names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tag {
    Null,
    /// A new object of this class; its body follows.
    New(String),
    /// A reference to an object already read (its table index).
    Ref(u32),
}

/// The object table.
#[derive(Debug, Default)]
pub struct Table {
    /// 1-based: (is a class, class name).
    load: Vec<(bool, String)>,
}

impl Table {
    /// The table index of the object read last (what a later reference to it names).
    pub fn last_index(&self) -> u32 {
        self.load.len() as u32
    }

    pub fn read_tag(&mut self, r: &mut Reader<'_>) -> Result<Tag> {
        let at = r.p;
        let mut tag = u32::from(r.u16()?);
        if tag == 0 {
            return Ok(Tag::Null);
        }
        let big = tag == 0x7FFF;
        if big {
            tag = r.u32()?;
        }
        if !big && tag == 0xFFFF {
            let _schema = r.u16()?;
            let n = r.u16()? as usize;
            let name = latin1(r.raw(n)?);
            self.load.push((true, name.clone()));
            self.load.push((false, name.clone()));
            return Ok(Tag::New(name));
        }
        let class_bit = if big { 0x8000_0000 } else { 0x8000 };
        let idx = (tag & !class_bit) as usize;
        if tag & class_bit != 0 {
            match self.load.get(idx.wrapping_sub(1)) {
                Some((true, name)) if idx >= 1 => {
                    let name = name.clone();
                    self.load.push((false, name.clone()));
                    Ok(Tag::New(name))
                }
                _ => Err(Stop {
                    at,
                    reason: format!("bad class reference {tag:#x}"),
                    inside: r.stack.clone(),
                }),
            }
        } else if idx >= 1 && idx <= self.load.len() {
            Ok(Tag::Ref(idx as u32))
        } else {
            Err(Stop {
                at,
                reason: format!("bad object reference {tag:#x}"),
                inside: r.stack.clone(),
            })
        }
    }
}
