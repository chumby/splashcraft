//! Just enough SWF reading to get ABC out: the header (`FWS`, or zlib-compressed `CWS`), the
//! tag list, `DoABC`/`DoABC2` blocks and `SymbolClass` entries.

use std::io::Read;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwfError(pub String);

impl std::fmt::Display for SwfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SwfError {}

pub const TAG_END: u16 = 0;
pub const TAG_DO_ABC: u16 = 72;
pub const TAG_SYMBOL_CLASS: u16 = 76;
pub const TAG_DO_ABC2: u16 = 82;

#[derive(Clone, Debug)]
pub struct Tag {
    pub code: u16,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Swf {
    pub version: u8,
    pub compressed: bool,
    /// The stage size from the header rectangle, in twips (xMax - xMin, yMax - yMin).
    pub frame_size: (i32, i32),
    pub tags: Vec<Tag>,
}

/// One ABC block. `DoABC` (72) blocks have no flags or name.
#[derive(Clone, Debug)]
pub struct DoAbc {
    pub flags: u32,
    pub name: String,
    pub abc: Vec<u8>,
}

impl DoAbc {
    /// `kDoAbcLazyInitializeFlag`.
    pub fn lazy_init(&self) -> bool {
        self.flags & 1 != 0
    }
}

/// Decompress (if needed) and split into tags. Stops at the End tag; a truncated last tag is an
/// error.
pub fn parse(data: &[u8]) -> Result<Swf, SwfError> {
    if data.len() < 8 {
        return Err(SwfError("not a SWF: too short".into()));
    }
    let version = data[3];
    let body: Vec<u8> = match &data[..3] {
        b"FWS" => data[8..].to_vec(),
        b"CWS" => {
            let mut out = Vec::new();
            let mut z = flate2::read::ZlibDecoder::new(&data[8..]);
            // A SWF whose zlib stream is cut short still has usable tags before the cut.
            if let Err(e) = z.read_to_end(&mut out)
                && out.is_empty()
            {
                return Err(SwfError(format!("bad zlib data: {e}")));
            }
            out
        }
        b"ZWS" => return Err(SwfError("LZMA-compressed SWFs are not supported".into())),
        _ => return Err(SwfError("not a SWF".into())),
    };
    let compressed = data[0] == b'C';
    if body.is_empty() {
        return Err(SwfError("SWF has no header".into()));
    }
    let nbits = (body[0] >> 3) as usize;
    let frame_size = header_rect_size(&body, nbits);
    let mut p = (5 + 4 * nbits).div_ceil(8) + 4;
    let mut tags = Vec::new();
    while p + 2 <= body.len() {
        let h = u16::from_le_bytes([body[p], body[p + 1]]);
        p += 2;
        let code = h >> 6;
        let mut len = (h & 63) as usize;
        if len == 63 {
            if p + 4 > body.len() {
                return Err(SwfError("truncated tag header".into()));
            }
            len = u32::from_le_bytes([body[p], body[p + 1], body[p + 2], body[p + 3]]) as usize;
            p += 4;
        }
        if len > body.len() - p {
            return Err(SwfError(format!("tag {code} runs past the end of the file")));
        }
        if code == TAG_END {
            break;
        }
        tags.push(Tag { code, data: body[p..p + len].to_vec() });
        p += len;
    }
    Ok(Swf { version, compressed, frame_size, tags })
}

/// Width and height of the header RECT (`nbits` signed fields xMin, xMax, yMin, yMax).
fn header_rect_size(body: &[u8], nbits: usize) -> (i32, i32) {
    let bit = |i: usize| -> u32 { body.get(i / 8).map(|b| ((b >> (7 - i % 8)) & 1) as u32).unwrap_or(0) };
    let field = |k: usize| -> i32 {
        if nbits == 0 {
            return 0;
        }
        let start = 5 + k * nbits;
        let mut v: u32 = 0;
        for i in 0..nbits {
            v = (v << 1) | bit(start + i);
        }
        // sign-extend
        let shift = 32 - nbits as u32;
        ((v << shift) as i32) >> shift
    };
    (field(1) - field(0), field(3) - field(2))
}

impl Swf {
    /// The ABC blocks, in file order.
    pub fn abc_blocks(&self) -> Vec<DoAbc> {
        let mut out = Vec::new();
        for t in &self.tags {
            match t.code {
                TAG_DO_ABC => out.push(DoAbc { flags: 0, name: String::new(), abc: t.data.clone() }),
                TAG_DO_ABC2 if t.data.len() >= 4 => {
                    let flags = u32::from_le_bytes([t.data[0], t.data[1], t.data[2], t.data[3]]);
                    let rest = &t.data[4..];
                    let z = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
                    let name = String::from_utf8_lossy(&rest[..z]).into_owned();
                    let abc = rest.get(z + 1..).unwrap_or(&[]).to_vec();
                    out.push(DoAbc { flags, name, abc });
                }
                _ => {}
            }
        }
        out
    }

    /// `SymbolClass` entries: (character id, class name). Id 0 is the document class.
    pub fn symbol_classes(&self) -> Vec<(u16, String)> {
        let mut out = Vec::new();
        for t in self.tags.iter().filter(|t| t.code == TAG_SYMBOL_CLASS) {
            let d = &t.data;
            if d.len() < 2 {
                continue;
            }
            let n = u16::from_le_bytes([d[0], d[1]]);
            let mut p = 2;
            for _ in 0..n {
                if p + 2 > d.len() {
                    break;
                }
                let id = u16::from_le_bytes([d[p], d[p + 1]]);
                p += 2;
                let z = d[p..].iter().position(|&b| b == 0).unwrap_or(d.len() - p);
                out.push((id, String::from_utf8_lossy(&d[p..p + z]).into_owned()));
                p += z + 1;
            }
        }
        out
    }
}
