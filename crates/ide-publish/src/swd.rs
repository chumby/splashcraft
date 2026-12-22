//! The SWD file legacy 5.5 writes beside an ActionScript 1.0/2.0 movie published with Permit
//! debugging (`d2_debug.swd`): `FWD`, version 7, then records, each a u32 type: 3, the movie's
//! DebugID (16 bytes); 0, a script (u32 module, u32 kind: 1 frame or class, 2 button, 3 clip; its
//! name and its text, each ending in a zero); 1, a line (u32 module, u32 line, u32 offset of the
//! line's first action in the uncompressed SWF). Legacy 5.5 lists its scripts in no fixed order,
//! some twice, and numbers them at random: here each script is listed once, followed by its lines.

/// What a piece of compiled code is in the movie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A DoAction body.
    Frame,
    /// Inside a DoInitAction (a class block, `#initclip`).
    Init,
    /// A clip handler in PlaceObject: also gives the handler's own line to its record.
    Clip(u32),
    /// A button handler in DefineButton2.
    Button,
}

#[derive(Debug, Clone)]
pub struct Piece {
    pub place: Place,
    pub actions: Vec<u8>,
    /// (line, offset in `actions`).
    pub lines: Vec<(u32, u32)>,
}

/// One script: its name in the debugger, kind, text and code.
#[derive(Debug, Clone)]
pub struct Script {
    pub name: String,
    pub kind: u32,
    pub text: String,
    pub pieces: Vec<Piece>,
}

/// Where the action blocks are in the uncompressed SWF `u`: (tag code, body start, end),
/// sprites' tags included.
fn regions(u: &[u8]) -> Vec<(u16, usize, usize)> {
    fn walk(u: &[u8], mut i: usize, end: usize, out: &mut Vec<(u16, usize, usize)>) {
        while i + 2 <= end {
            let cl = u16::from_le_bytes([u[i], u[i + 1]]);
            let (code, mut len, mut h) = (cl >> 6, (cl & 63) as usize, 2);
            if len == 63 && i + 6 <= end {
                len = u32::from_le_bytes([u[i + 2], u[i + 3], u[i + 4], u[i + 5]]) as usize;
                h = 6;
            }
            let (s, e) = (i + h, (i + h + len).min(end));
            match code {
                12 | 26 | 70 | 34 => out.push((code, s, e)),
                59 => out.push((code, s + 2, e)),
                39 => walk(u, s + 4, e, out),
                _ => {}
            }
            i = e;
        }
    }
    let mut out = Vec::new();
    if u.len() > 8 {
        let nbits = (u[8] >> 3) as usize;
        walk(u, 8 + (5 + 4 * nbits).div_ceil(8) + 4, u.len(), &mut out);
    }
    out
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The SWD for `swf` (as published, compressed or not), with module numbers from `random`.
pub fn swd(
    swf: &[u8],
    id: &[u8; 16],
    scripts: &[Script],
    random: &mut crate::protect::Random,
) -> Vec<u8> {
    let u = match swf.get(..3) {
        Some(b"CWS") => {
            let mut u = swf[..8].to_vec();
            u.extend(miniz_oxide::inflate::decompress_to_vec_zlib(&swf[8..]).unwrap_or_default());
            u
        }
        _ => swf.to_vec(),
    };
    let flag_bytes = if u.get(3).is_some_and(|&v| v >= 6) {
        4
    } else {
        2
    };
    let regions = regions(&u);
    let mut used = vec![false; regions.len()];
    let mut out = b"FWD\x07".to_vec();
    let u32le = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    u32le(&mut out, 3);
    out.extend_from_slice(id);
    let mut modules: Vec<u32> = Vec::new();
    for s in scripts {
        let module = loop {
            let m = (random.next() & 0x7fff) as u32;
            if m != 0 && !modules.contains(&m) {
                break m;
            }
        };
        modules.push(module);
        u32le(&mut out, 0);
        u32le(&mut out, module);
        u32le(&mut out, s.kind);
        for t in [&s.name, &s.text] {
            out.extend_from_slice(t.as_bytes());
            out.push(0);
        }
        for p in &s.pieces {
            // Where its code is: the first unclaimed block of its kind holding it (a frame's
            // is the whole DoAction).
            let codes: &[u16] = match p.place {
                Place::Frame => &[12],
                Place::Init => &[59],
                Place::Clip(_) => &[26, 70],
                Place::Button => &[34],
            };
            let at = regions.iter().enumerate().find_map(|(k, &(c, a, b))| {
                if used[k] || !codes.contains(&c) {
                    return None;
                }
                let body = &u[a..b];
                let at = if p.place == Place::Frame {
                    (body == p.actions.as_slice()).then_some(0)
                } else {
                    find(body, &p.actions)
                }?;
                Some((k, a + at))
            });
            let Some((k, at)) = at else { continue };
            // A DoAction or a class's DoInitAction is one piece; handlers share their tag.
            if matches!(p.place, Place::Frame) {
                used[k] = true;
            }
            if let Place::Clip(line) = p.place {
                // The handler's record: its event flags and size before the actions.
                let record = at.saturating_sub(flag_bytes + 4);
                for v in [1, module, line, record as u32] {
                    u32le(&mut out, v);
                }
            }
            for &(line, off) in &p.lines {
                u32le(&mut out, 1);
                u32le(&mut out, module);
                u32le(&mut out, line);
                u32le(&mut out, at as u32 + off);
            }
        }
    }
    out
}
