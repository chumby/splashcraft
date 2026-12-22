//! A tolerant OLE2 compound-file reader.
//!
//! Legacy 5.5 wrote compound files that strict readers reject (MiniFAT chains pointing past the
//! mini stream, FAT references to free sectors). This reader follows chains with cycle and range
//! guards, keeps whatever it can read, and reports each repair as a warning.

use crate::Error;

const FREE: u32 = 0xFFFF_FFFF;
const END: u32 = 0xFFFF_FFFE;
const NOSTREAM: u32 = 0xFFFF_FFFF;

#[derive(Debug, Clone)]
pub struct Entry {
    /// Path with `/` separators, without a leading `/`.
    pub path: String,
    pub data: Vec<u8>,
    /// The size the directory states (data may be shorter if a chain was broken).
    pub stated_size: u64,
}

#[derive(Debug, Default)]
pub struct Compound {
    pub streams: Vec<Entry>,
    pub warnings: Vec<String>,
}

struct Dir {
    name: String,
    kind: u8,
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    size: u64,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(FREE, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

struct Reader<'a> {
    b: &'a [u8],
    ssz: usize,
    fat: Vec<u32>,
    warnings: Vec<String>,
}

impl Reader<'_> {
    fn sector(&self, s: u32) -> Option<&[u8]> {
        let off = (s as usize).checked_add(1)?.checked_mul(self.ssz)?;
        let end = off + self.ssz;
        if end <= self.b.len() {
            Some(&self.b[off..end])
        } else if off < self.b.len() {
            Some(&self.b[off..]) // short last sector
        } else {
            None
        }
    }

    /// Sector numbers of a FAT chain, stopping at END, bad links or cycles.
    fn chain(&mut self, start: u32, what: &str) -> Vec<u32> {
        let mut out = Vec::new();
        let mut s = start;
        let mut seen = std::collections::HashSet::new();
        while s != END && s != FREE {
            if (s as usize) >= self.fat.len() || self.sector(s).is_none() || !seen.insert(s) {
                self.warnings
                    .push(format!("{what}: chain broken at sector {s}"));
                break;
            }
            out.push(s);
            s = self.fat[s as usize];
        }
        out
    }

    fn read_chain(&mut self, start: u32, what: &str) -> Vec<u8> {
        let chain = self.chain(start, what);
        let mut v = Vec::with_capacity(chain.len() * self.ssz);
        for s in chain {
            v.extend_from_slice(self.sector(s).unwrap_or(&[]));
        }
        v
    }
}

pub fn read(b: &[u8]) -> Result<Compound, Error> {
    if !crate::is_ole(b) || b.len() < 512 {
        return Err(Error::NotOle);
    }
    let shift = u16_at(b, 0x1E);
    let mini_shift = u16_at(b, 0x20);
    if !(7..=16).contains(&shift) || mini_shift > shift {
        return Err(Error::Cfb(format!("bad sector shift {shift}/{mini_shift}")));
    }
    let ssz = 1usize << shift;
    let msz = 1usize << mini_shift;
    let n_fat = u32_at(b, 0x2C) as usize;
    let dir_start = u32_at(b, 0x30);
    let cutoff = u64::from(u32_at(b, 0x38));
    let minifat_start = u32_at(b, 0x3C);
    let mut difat_sector = u32_at(b, 0x44);
    let n_difat = u32_at(b, 0x48) as usize;

    let mut r = Reader {
        b,
        ssz,
        fat: Vec::new(),
        warnings: Vec::new(),
    };

    // DIFAT: 109 entries in the header, then a chain of DIFAT sectors.
    let mut fat_sectors: Vec<u32> = (0..109)
        .map(|i| u32_at(b, 0x4C + 4 * i))
        .filter(|&s| s != FREE)
        .collect();
    let mut guard = 0;
    while difat_sector != END && difat_sector != FREE && guard <= n_difat {
        let Some(sec) = r.sector(difat_sector) else {
            r.warnings
                .push(format!("DIFAT sector {difat_sector} out of range"));
            break;
        };
        let per = ssz / 4 - 1;
        fat_sectors.extend((0..per).map(|i| u32_at(sec, 4 * i)).filter(|&s| s != FREE));
        difat_sector = u32_at(sec, 4 * per);
        guard += 1;
    }
    if fat_sectors.len() != n_fat {
        r.warnings.push(format!(
            "header says {n_fat} FAT sectors, DIFAT lists {}",
            fat_sectors.len()
        ));
    }
    let mut fat = Vec::new();
    for s in fat_sectors {
        match r.sector(s) {
            Some(sec) => fat.extend((0..sec.len() / 4).map(|i| u32_at(sec, 4 * i))),
            None => r.warnings.push(format!("FAT sector {s} out of range")),
        }
    }
    r.fat = fat;

    // Directory.
    let dir_bytes = r.read_chain(dir_start, "directory");
    let dirs: Vec<Dir> = dir_bytes
        .as_chunks::<128>()
        .0
        .iter()
        .map(|e| {
            let nlen = (u16_at(e, 0x40) as usize).min(64);
            let units: Vec<u16> = e[..nlen.saturating_sub(2)]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            Dir {
                name: String::from_utf16_lossy(&units),
                kind: e[0x42],
                left: u32_at(e, 0x44),
                right: u32_at(e, 0x48),
                child: u32_at(e, 0x4C),
                start: u32_at(e, 0x74),
                // Version 3 files only use the low 32 bits.
                size: if shift == 9 {
                    u64::from(u32_at(e, 0x78))
                } else {
                    u64::from(u32_at(e, 0x78)) | (u64::from(u32_at(e, 0x7C)) << 32)
                },
            }
        })
        .collect();
    let Some(root) = dirs.first().filter(|d| d.kind == 5) else {
        return Err(Error::Cfb("no root entry".into()));
    };

    // Mini stream and MiniFAT.
    let mini_stream = r.read_chain(root.start, "mini stream");
    let minifat_bytes = r.read_chain(minifat_start, "MiniFAT");
    let minifat: Vec<u32> = (0..minifat_bytes.len() / 4)
        .map(|i| u32_at(&minifat_bytes, 4 * i))
        .collect();

    // Walk the tree of each storage (red-black tree of siblings under `child`).
    let mut out = Compound::default();
    let mut stack: Vec<(u32, String)> = vec![(root.child, String::new())];
    let mut visited = std::collections::HashSet::new();
    while let Some((id, prefix)) = stack.pop() {
        if id == NOSTREAM {
            continue;
        }
        let Some(d) = dirs.get(id as usize) else {
            r.warnings
                .push(format!("directory entry {id} out of range"));
            continue;
        };
        if !visited.insert(id) {
            r.warnings.push(format!("directory cycle at entry {id}"));
            continue;
        }
        stack.push((d.left, prefix.clone()));
        stack.push((d.right, prefix.clone()));
        let path = if prefix.is_empty() {
            d.name.clone()
        } else {
            format!("{prefix}/{}", d.name)
        };
        match d.kind {
            1 => stack.push((d.child, path)),
            2 => {
                let mut data = if d.size < cutoff {
                    read_mini(&mini_stream, &minifat, msz, d.start, &path, &mut r.warnings)
                } else {
                    r.read_chain(d.start, &path)
                };
                if (data.len() as u64) < d.size {
                    r.warnings
                        .push(format!("{path}: read {} of {} bytes", data.len(), d.size));
                } else {
                    data.truncate(d.size as usize);
                }
                out.streams.push(Entry {
                    path,
                    data,
                    stated_size: d.size,
                });
            }
            _ => {}
        }
    }
    // Directory order (by entry id) is what legacy 5.5 wrote; keep a stable, readable order.
    out.streams.sort_by_key(|a| natural_key(&a.path));
    out.warnings = r.warnings;
    Ok(out)
}

fn read_mini(
    mini: &[u8],
    minifat: &[u32],
    msz: usize,
    start: u32,
    what: &str,
    warnings: &mut Vec<String>,
) -> Vec<u8> {
    let mut v = Vec::new();
    let mut s = start;
    let mut seen = std::collections::HashSet::new();
    while s != END && s != FREE {
        let off = s as usize * msz;
        if off + msz > mini.len() || (s as usize) >= minifat.len() || !seen.insert(s) {
            warnings.push(format!("{what}: mini chain broken at mini sector {s}"));
            break;
        }
        v.extend_from_slice(&mini[off..off + msz]);
        s = minifat[s as usize];
    }
    v
}

/// Sort key that orders `Page 2` before `Page 10`.
fn natural_key(s: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut num: Option<u64> = None;
    for c in s.chars() {
        if let Some(d) = c.to_digit(10) {
            num = Some(
                num.unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(u64::from(d)),
            );
        } else {
            if let Some(n) = num.take() {
                out.push((std::mem::take(&mut text), n));
            }
            text.push(c);
        }
    }
    out.push((text, num.unwrap_or(0)));
    out
}
