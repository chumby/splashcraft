//! Swatch files (the Swatches panel's Add Colors…, Replace Colors…, Save Colors…), so the
//! same colours and gradients can be used across documents:
//!
//! - Color Set (`.clr`): MFC `CArchive` data. A `CColorList` of solids, an end mark,
//!   a second `CColorList` (class tag `0x8001`) of gradients, an end mark. Each item is a
//!   `CColorDef`: a version byte, RGBA, a 16-bit fill type (0 solid, `0x10` linear, `0x12`
//!   radial, as in SWF); a solid then has hue, saturation and lightness (16 bits each,
//!   0–240), a gradient a matrix (six 32-bit values, 16.16, identity), a stop count byte,
//!   (version 4) eight zero bytes, the stops (ratio byte, RGBA) and six zero bytes. The
//!   sets legacy 5.5 ships (`Color Sets/*.clr`) are version 3 with end marks `00`; legacy 5.5's Save
//!   Colors writes version 4 with end marks `01 00` (`tests/data/swatches-legacy.clr`), which
//!   is what we write, byte for byte.
//! - Color Table (`.act`): 256 RGB triplets (legacy 5.5 writes the colours, then zeros: 768
//!   bytes), sometimes followed by a big-endian count and transparent index. Solids only.
//! - GIF (read only): its colour table (the global one, else the first image's).
//!
//! A colour table (`.act`, GIF) brings each of its colours once, in order (legacy 5.5 drops
//! repeats, so a padded table's blacks become one), and only solids: loading one leaves the
//! document's gradients as they are ([`has_gradients`]).

use ide_geom::xfl::GradientPaint;

use crate::swatches::{Hsl, Swatches, hsl};

/// A swatch file's format, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Clr,
    Act,
}

impl Format {
    /// The format for a file name (`.clr` or `.act`, any case).
    pub fn of(name: &str) -> Option<Self> {
        let n = name.to_ascii_lowercase();
        if n.ends_with(".clr") {
            Some(Self::Clr)
        } else if n.ends_with(".act") {
            Some(Self::Act)
        } else {
            None
        }
    }
}

const LIST: &[u8] = b"CColorList";
/// The `CColorDef` version legacy 5.5's Save Colors writes.
const VERSION: u8 = 4;
/// A list's end mark in that version.
const END: [u8; 2] = [1, 0];
const DEF: &[u8] = b"CColorDef";
const LINEAR: u16 = 0x10;
const RADIAL: u16 = 0x12;
const FOCAL: u16 = 0x13;

/// Reads a `.clr` or `.act` file (told apart by its contents).
pub fn read(bytes: &[u8]) -> Result<Swatches, String> {
    read_full(bytes).map(|r| r.0)
}

/// [`read`], with each solid's stored hue, saturation and lightness (a colour set's; a
/// colour table has none).
pub fn read_full(bytes: &[u8]) -> Result<(Swatches, Vec<Option<Hsl>>), String> {
    let table = |colors: Vec<[u8; 3]>| {
        let mut solids: Vec<(String, f64)> = Vec::new();
        for c in colors {
            let h = hex(c[0], c[1], c[2]);
            if !solids.iter().any(|(s, _)| *s == h) {
                solids.push((h, 1.0));
            }
        }
        let n = solids.len();
        (
            Swatches {
                solids,
                gradients: Vec::new(),
            },
            vec![None; n],
        )
    };
    if is_clr(bytes) {
        read_clr(bytes)
    } else if bytes.starts_with(b"GIF8") {
        gif_colors(bytes).map(table)
    } else if bytes.len() == 768 || bytes.len() == 772 {
        Ok(table(act_colors(bytes)))
    } else {
        Err("not a Color Set (.clr), Color Table (.act) or GIF file".into())
    }
}

fn is_clr(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xFF, 0, 0, LIST.len() as u8, 0]) && bytes[6..].starts_with(LIST)
}

/// Whether a swatch file holds gradients too (a colour set) rather than only colours (a
/// colour table or GIF): loading one of the latter replaces only the solids.
pub fn has_gradients(bytes: &[u8]) -> bool {
    is_clr(bytes)
}

/// A GIF's colour table: the global one, else the first image's local one.
fn gif_colors(b: &[u8]) -> Result<Vec<[u8; 3]>, String> {
    let bad = || "not a readable GIF".to_owned();
    let table = |at: usize, flags: u8| -> Result<Vec<[u8; 3]>, String> {
        let n = 3usize << ((flags & 7) + 1);
        let t = b.get(at..at + n).ok_or_else(bad)?;
        Ok(t.chunks(3).map(|c| [c[0], c[1], c[2]]).collect())
    };
    let flags = *b.get(10).ok_or_else(bad)?;
    if flags & 0x80 != 0 {
        return table(13, flags);
    }
    // No global table: walk the blocks to the first image descriptor.
    let mut i = 13;
    loop {
        match b.get(i) {
            Some(0x21) => {
                // An extension: its label, then data sub-blocks up to a zero length.
                i += 2;
                while let Some(&n) = b.get(i) {
                    i += 1 + usize::from(n);
                    if n == 0 {
                        break;
                    }
                }
            }
            Some(0x2C) => {
                let f = *b.get(i + 9).ok_or_else(bad)?;
                if f & 0x80 == 0 {
                    return Err("the GIF has no colour table".into());
                }
                return table(i + 10, f);
            }
            _ => return Err(bad()),
        }
    }
}

fn hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
    /// MFC's map of classes by index (objects take indices too).
    classes: Vec<(u16, Vec<u8>)>,
    next: u16,
    /// The solids' stored hue, saturation and lightness.
    hsl: Vec<Option<Hsl>>,
}

impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self
            .b
            .get(self.i..self.i + n)
            .ok_or_else(|| format!("the file ends early (at byte {})", self.i))?;
        self.i += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let s = self.bytes(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn i32(&mut self) -> Result<i32, String> {
        let s = self.bytes(4)?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    /// An object's class: a new class (`0xFFFF`, schema, name) or a reference to one.
    fn class(&mut self) -> Result<Vec<u8>, String> {
        let tag = self.u16()?;
        let name = if tag == 0xFFFF {
            let _schema = self.u16()?;
            let n = usize::from(self.u16()?);
            let name = self.bytes(n)?.to_vec();
            self.classes.push((self.next, name.clone()));
            self.next += 1;
            name
        } else if tag & 0x8000 != 0 {
            let idx = tag & 0x7FFF;
            self.classes
                .iter()
                .find(|(i, _)| *i == idx)
                .map(|(_, n)| n.clone())
                .ok_or_else(|| format!("unknown class reference {tag:#06x}"))?
        } else {
            return Err(format!("unexpected tag {tag:#06x} at byte {}", self.i - 2));
        };
        // The object itself takes the next index.
        self.next += 1;
        Ok(name)
    }
    /// A list's items into `sw`; returns the items' version (3 when it has none).
    fn list(&mut self, sw: &mut Swatches) -> Result<u8, String> {
        let count = self.u16()?;
        let mut version = 3;
        for _ in 0..count {
            if self.class()? != DEF {
                return Err("a colour list holds something other than colours".into());
            }
            version = self.u8()?;
            let c = self.bytes(4)?.to_vec();
            match self.u16()? {
                0 => {
                    let (h, s, l) = (self.u16()?, self.u16()?, self.u16()?);
                    self.hsl
                        .push(Some((u32::from(h), u32::from(s), u32::from(l))));
                    sw.solids
                        .push((hex(c[0], c[1], c[2]), f64::from(c[3]) / 255.0));
                }
                kind @ (LINEAR | RADIAL | FOCAL) => {
                    for _ in 0..6 {
                        self.i32()?;
                    }
                    let n = self.u8()?;
                    if version >= 4 {
                        self.bytes(8)?;
                    }
                    let mut stops = Vec::with_capacity(usize::from(n));
                    for _ in 0..n {
                        let ratio = self.u8()?;
                        let s = self.bytes(4)?;
                        stops.push((
                            f64::from(ratio) / 255.0,
                            hex(s[0], s[1], s[2]),
                            f64::from(s[3]) / 255.0,
                        ));
                    }
                    self.bytes(6)?;
                    sw.gradients.push(GradientPaint {
                        radial: kind != LINEAR,
                        stops,
                        ..Default::default()
                    });
                }
                other => return Err(format!("unknown fill type {other:#x}")),
            }
        }
        Ok(version)
    }
}

fn read_clr(bytes: &[u8]) -> Result<(Swatches, Vec<Option<Hsl>>), String> {
    let mut r = Reader {
        b: bytes,
        i: 0,
        classes: Vec::new(),
        next: 1,
        hsl: Vec::new(),
    };
    if r.class()? != LIST {
        return Err("not a Color Set".into());
    }
    let mut sw = Swatches {
        solids: Vec::new(),
        gradients: Vec::new(),
    };
    let version = r.list(&mut sw)?;
    // The end mark (`00`, or `01 00` in version 4), then the gradients' list, if any.
    let mark = if version >= 4 { 2 } else { 1 };
    if bytes.len() > r.i + mark {
        r.bytes(mark)?;
        if r.class()? != LIST {
            return Err("unexpected data after the colours".into());
        }
        r.list(&mut sw)?;
    }
    Ok((sw, r.hsl))
}

fn act_colors(bytes: &[u8]) -> Vec<[u8; 3]> {
    let count = if bytes.len() == 772 {
        usize::from(u16::from_be_bytes([bytes[768], bytes[769]])).clamp(1, 256)
    } else {
        256
    };
    bytes[..count * 3]
        .chunks(3)
        .map(|c| [c[0], c[1], c[2]])
        .collect()
}

/// Writes swatches as `format` (a Color Table keeps the first 256 solids only).
pub fn write(sw: &Swatches, format: Format) -> Vec<u8> {
    write_full(sw, &[], format)
}

/// [`write`], with the solids' stored hue, saturation and lightness where known (computed
/// for the others).
pub fn write_full(sw: &Swatches, stored: &[Option<Hsl>], format: Format) -> Vec<u8> {
    match format {
        Format::Clr => write_clr(sw, stored),
        Format::Act => write_act(sw),
    }
}

fn rgb(color: &str) -> [u8; 3] {
    let v = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

fn alpha(a: f64) -> u8 {
    (a.clamp(0.0, 1.0) * 255.0).round() as u8
}

struct Writer {
    out: Vec<u8>,
    /// MFC's next index, and the index `CColorDef` got once written.
    next: u16,
    def: Option<u16>,
}

impl Writer {
    fn u16(&mut self, v: u16) {
        self.out.extend(v.to_le_bytes());
    }
    fn new_class(&mut self, name: &[u8]) -> u16 {
        self.u16(0xFFFF);
        self.u16(0);
        self.u16(name.len() as u16);
        self.out.extend(name);
        let i = self.next;
        self.next += 2; // the class, then the object
        i
    }
    fn def_tag(&mut self) {
        match self.def {
            Some(i) => {
                self.u16(0x8000 | i);
                self.next += 1;
            }
            None => self.def = Some(self.new_class(DEF)),
        }
    }
    fn solid(&mut self, color: &str, a: f64, stored: Option<Hsl>) {
        self.def_tag();
        self.out.push(VERSION);
        self.out.extend(rgb(color));
        self.out.push(alpha(a));
        self.u16(0);
        let (h, s, l) = stored.unwrap_or_else(|| hsl(color));
        for v in [h, s, l] {
            self.u16(v as u16);
        }
    }
    fn gradient(&mut self, g: &GradientPaint) {
        self.def_tag();
        self.out.extend([VERSION, 0, 0, 0, 0xFF]);
        self.u16(if g.radial { RADIAL } else { LINEAR });
        for v in [0x1_0000i32, 0, 0, 0x1_0000, 0, 0] {
            self.out.extend(v.to_le_bytes());
        }
        let stops = &g.stops[..g.stops.len().min(15)];
        self.out.push(stops.len() as u8);
        self.out.extend([0; 8]);
        for (p, c, a) in stops {
            self.out.push((p.clamp(0.0, 1.0) * 255.0).round() as u8);
            self.out.extend(rgb(c));
            self.out.push(alpha(*a));
        }
        self.out.extend([0; 6]);
    }
}

fn write_clr(sw: &Swatches, stored: &[Option<Hsl>]) -> Vec<u8> {
    let mut w = Writer {
        out: Vec::new(),
        next: 1,
        def: None,
    };
    w.new_class(LIST);
    w.u16(sw.solids.len().min(usize::from(u16::MAX)) as u16);
    for (i, (c, a)) in sw.solids.iter().enumerate() {
        w.solid(c, *a, stored.get(i).copied().flatten());
    }
    w.out.extend(END);
    // The gradients' list: a second object of class CColorList (index 1).
    w.u16(0x8001);
    w.next += 1;
    w.u16(sw.gradients.len().min(usize::from(u16::MAX)) as u16);
    for g in &sw.gradients {
        w.gradient(g);
    }
    w.out.extend(END);
    w.out
}

/// As legacy 5.5 writes it: the colours, then zeros to 256 (no count).
fn write_act(sw: &Swatches) -> Vec<u8> {
    let mut out = vec![0u8; 768];
    for (i, (c, _)) in sw.solids.iter().take(256).enumerate() {
        out[i * 3..i * 3 + 3].copy_from_slice(&rgb(c));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Swatches {
        Swatches {
            solids: vec![("#FFFFFF".into(), 1.0), ("#00FFFF".into(), 0.4)],
            gradients: vec![
                GradientPaint {
                    radial: false,
                    stops: vec![(0.0, "#FFFFFF".into(), 1.0), (1.0, "#000000".into(), 1.0)],
                    ..Default::default()
                },
                GradientPaint {
                    radial: true,
                    stops: vec![(0.0, "#FF0000".into(), 1.0), (1.0, "#000000".into(), 1.0)],
                    ..Default::default()
                },
            ],
        }
    }

    /// The swatches legacy 5.5 saved with Save Colors, after loading a file of ours with Replace
    /// Colors: ours write the same bytes and read back the same.
    fn probe() -> Swatches {
        Swatches {
            solids: vec![
                ("#123456".into(), 1.0),
                ("#ABCDEF".into(), 1.0),
                ("#FF8000".into(), 0.4),
                ("#000000".into(), 1.0),
                ("#FFFFFF".into(), 1.0),
            ],
            gradients: vec![
                GradientPaint {
                    radial: false,
                    stops: vec![
                        (0.0, "#112233".into(), 1.0),
                        (128.0 / 255.0, "#FFEE00".into(), 0.6),
                        (1.0, "#00AA55".into(), 1.0),
                    ],
                    ..Default::default()
                },
                GradientPaint {
                    radial: true,
                    stops: vec![(0.0, "#FF00FF".into(), 1.0), (1.0, "#000000".into(), 1.0)],
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    fn clr_as_legacy_writes_it() {
        let legacy = include_bytes!("../tests/data/swatches-legacy.clr");
        assert_eq!(write(&probe(), Format::Clr), legacy);
        assert_eq!(read(legacy).unwrap(), probe());
        assert_eq!(read(&write(&sample(), Format::Clr)).unwrap(), sample());
    }

    #[test]
    fn act_as_legacy_writes_it() {
        let legacy = include_bytes!("../tests/data/swatches-legacy.act");
        assert_eq!(write(&probe(), Format::Act), legacy);
        // Each colour once (legacy 5.5 read this table back as these 5).
        let back = read(legacy).unwrap();
        let want: Vec<(String, f64)> = probe().solids.into_iter().map(|(c, _)| (c, 1.0)).collect();
        assert_eq!(back.solids, want);
        assert!(back.gradients.is_empty() && !has_gradients(legacy));
        // With a count after the colours (Photoshop's), only those.
        let mut counted = legacy.to_vec();
        counted.extend([0, 3, 0xFF, 0xFF]);
        assert_eq!(read(&counted).unwrap().solids.len(), 3);
        assert!(read(b"hello").is_err());
    }

    /// A GIF's colour table, each colour once (legacy 5.5 read this one, an 8-entry table with a
    /// repeat and black padding, as these 5).
    #[test]
    fn reads_gif_colors() {
        let mut gif = b"GIF87a\x04\x00\x02\x00\x82\x00\x00".to_vec();
        gif.extend([
            0x12, 0x34, 0x56, 0xAB, 0xCD, 0xEF, 0xFF, 0x80, 0x00, 0x12, 0x34, 0x56, 0x00, 0xAA,
            0x55, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]);
        gif.extend(b",\x00\x00\x00\x00\x04\x00\x02\x00\x00\x02\x02\x44\x01\x00;");
        let sw = read(&gif).unwrap();
        let got: Vec<&str> = sw.solids.iter().map(|c| c.0.as_str()).collect();
        assert_eq!(got, ["#123456", "#ABCDEF", "#FF8000", "#00AA55", "#000000"]);
        assert!(!has_gradients(&gif));
        // A local table only.
        let mut local = b"GIF89a\x01\x00\x01\x00\x00\x00\x00".to_vec();
        local.extend(b"!\xF9\x04\x00\x00\x00\x00\x00");
        local.extend(b",\x00\x00\x00\x00\x01\x00\x01\x00\x80");
        local.extend([0xFF, 0, 0, 0, 0, 0xFF]);
        local.extend(b"\x02\x02\x44\x01\x00;");
        let got: Vec<String> = read(&local)
            .unwrap()
            .solids
            .into_iter()
            .map(|c| c.0)
            .collect();
        assert_eq!(got, ["#FF0000", "#0000FF"]);
    }
}
