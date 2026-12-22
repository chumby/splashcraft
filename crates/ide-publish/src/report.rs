//! Publish Settings' "Generate size report": `<SWF name> Report.txt` beside the SWF, as legacy 5.5
//! writes it.
//!
//! Every count is the uncompressed bytes it stands for times the movie's compression (the
//! SWF's size over its uncompressed size less the End tag), rounded down: whole tags for the
//! metadata, shapes, text (with its CSMTextSettings), fonts (with their alignment zones and
//! name), bitmaps and sounds; the actions for scripts (a DoAction's body, a registerClass
//! DoInitAction's actions, an instance's clip actions or button actions); whole tags for
//! ActionScript 3.0's DoABC and the ActionScript 2.0 classes' sprites, exports and init
//! actions. A frame is its tags up to its ShowFrame (the first with the header). The text is
//! UTF-8 with a byte order mark, LF line ends.

use std::collections::{BTreeSet, HashMap, HashSet};

/// Who a character belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// A scene's or symbol's own element.
    Timeline(String),
    Bitmap(String),
    Sound(String),
}

/// A compiled script: where it is, whose it is, how many bytes it counts, and code to find it
/// by in the SWF (for the listing's order).
#[derive(Debug, Clone)]
pub struct Script {
    pub location: String,
    pub owner: String,
    pub bytes: usize,
    pub find: Vec<u8>,
    pub kind: Kind,
}

/// Where a script's code is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A DoAction's body.
    Frame,
    /// A DoInitAction's actions.
    Init,
    /// Inside a PlaceObject (clip actions) or a DefineButton2.
    Handler,
}

/// What the publisher knows that the SWF doesn't say.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub swf_name: String,
    /// Scene names, in order, and their frame counts.
    pub scenes: Vec<String>,
    pub scene_frames: Vec<u32>,
    /// The library's symbols, in the report's order (the file's).
    pub symbols: Vec<String>,
    pub owners: HashMap<u16, Owner>,
    /// Fonts' PostScript names, by id (the report's name for them).
    pub font_names: HashMap<u16, String>,
    pub scripts: Vec<Script>,
    /// `Some(2)` or `Some(3)`: the ActionScript classes' export frame (1-based) is marked.
    pub as_version: Option<u32>,
    pub export_frame: u32,
    /// Bitmaps by library name: their original bytes (the stored rows) and compression.
    pub bitmaps: HashMap<String, (usize, String)>,
    /// Publish Settings' compression code for event sounds.
    pub event_compress: u32,
    /// The sounds published as the MP3s they were imported as.
    pub native_sounds: HashSet<String>,
    /// The library's bitmaps and sounds, the newest first: the report's order.
    pub newest: Vec<String>,
    /// The symbols' characters.
    pub symbol_ids: HashMap<String, u16>,
}

/// The raw (uncompressed) counts of a report.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Data {
    pub swf_name: String,
    /// The metadata tag's bytes and text.
    pub metadata: Option<(usize, String)>,
    /// Per frame: its bytes and the label in the Scene column.
    pub frames: Vec<(usize, String)>,
    /// Per scene and per symbol: name, its shapes', texts' (each with its CSMTextSettings)
    /// and scripts' bytes, each rounded on its own before they are added up.
    pub scenes: Vec<Row>,
    pub symbols: Vec<Row>,
    /// Name, bytes, characters.
    pub fonts: Vec<(String, usize, String)>,
    /// Bytes, location.
    pub scripts: Vec<(usize, String)>,
    /// Name, compressed bytes, original bytes, compression.
    pub bitmaps: Vec<(String, usize, usize, String)>,
    pub stream: Option<String>,
    pub event: Option<String>,
    /// Name, bytes, format.
    pub sounds: Vec<(String, usize, String)>,
}

/// A scene's or symbol's line: name, shapes, texts, scripts.
pub type Row = (String, Vec<usize>, Vec<usize>, Vec<usize>);

struct Tag {
    code: u16,
    /// Header included.
    start: usize,
    body: usize,
    end: usize,
    /// The sprite it is inside.
    inner: Option<u16>,
}

fn walk(u: &[u8], mut i: usize, end: usize, out: &mut Vec<Tag>, inner: Option<u16>) {
    while i + 2 <= end {
        let cl = u16::from_le_bytes([u[i], u[i + 1]]);
        let (code, mut len, mut h) = (cl >> 6, (cl & 63) as usize, 2);
        if len == 63 && i + 6 <= end {
            len = u32::from_le_bytes([u[i + 2], u[i + 3], u[i + 4], u[i + 5]]) as usize;
            h = 6;
        }
        let e = (i + h + len).min(end);
        out.push(Tag {
            code,
            start: i,
            body: i + h,
            end: e,
            inner,
        });
        if code == 39 && e >= i + h + 4 {
            let sprite = u16::from_le_bytes([u[i + h], u[i + h + 1]]);
            walk(u, i + h + 4, e, out, Some(sprite));
        }
        i = e;
        if code == 0 {
            break;
        }
    }
}

/// The uncompressed SWF.
fn inflate(swf: &[u8]) -> Vec<u8> {
    match swf.get(..3) {
        Some(b"CWS") => {
            let mut u = swf[..8].to_vec();
            u.extend(miniz_oxide::inflate::decompress_to_vec_zlib(&swf[8..]).unwrap_or_default());
            u
        }
        _ => swf.to_vec(),
    }
}

fn id_of(u: &[u8], t: &Tag) -> Option<u16> {
    (t.end >= t.body + 2).then(|| u16::from_le_bytes([u[t.body], u[t.body + 1]]))
}

/// "11KHz Mono 16 kbps MP3" from a sound's format byte and its first MP3 frame. Legacy 5.5 calls
/// Raw "0 bit ADPCM" and Speech "0 kbps MP3".
fn sound_format(flags: u8, data: &[u8]) -> String {
    let codec = match flags >> 4 {
        2 => mp3_kbps(data).map_or("MP3".to_owned(), |k| format!("{k} kbps MP3")),
        1 => format!("{} bit ADPCM", data.first().map_or(4, |b| (b >> 6) + 2)),
        4..=6 => "0 kbps MP3".to_owned(),
        _ => "0 bit ADPCM".to_owned(),
    };
    rate_format((flags >> 2) & 3, flags & 1 != 0, &codec)
}

fn rate_format(rate: u8, stereo: bool, codec: &str) -> String {
    let rate = [" 5KHz", "11KHz", "22KHz", "44KHz"][usize::from(rate & 3)];
    let ch = if stereo { "Stereo" } else { "Mono" };
    format!("{rate} {ch} {codec}")
}

/// Publish Settings' compression code, as the report puts it.
fn compress_name(code: u32) -> String {
    match code {
        0 | 2..=5 => format!("{code} bit ADPCM"),
        6..=17 => format!("{} kbps MP3", crate::sound::KBPS[code as usize - 6]),
        _ => "0 kbps MP3".to_owned(),
    }
}

/// The bit rate of the first MP3 frame header in `data`.
fn mp3_kbps(data: &[u8]) -> Option<u32> {
    let i = data
        .windows(2)
        .position(|w| w[0] == 0xff && w[1] & 0xe0 == 0xe0)?;
    let (b1, b2) = (data[i + 1], *data.get(i + 2)?);
    let version = (b1 >> 3) & 3; // 3: MPEG 1, 2: MPEG 2, 0: MPEG 2.5
    let index = usize::from(b2 >> 4);
    const V1: [u32; 16] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
    ];
    const V2: [u32; 16] = [
        0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
    ];
    let k = if version == 3 { V1[index] } else { V2[index] };
    (k > 0).then_some(k)
}

/// A font tag's name and characters (DefineFont2/3).
fn font_info(b: &[u8]) -> Option<(String, String)> {
    let flags = *b.get(2)?;
    let n = usize::from(*b.get(4)?);
    let name = String::from_utf8_lossy(b.get(5..5 + n)?)
        .trim_end_matches('\0')
        .to_owned();
    let mut i = 5 + n;
    let glyphs = usize::from(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]));
    i += 2;
    let wide_offsets = flags & 0x08 != 0;
    let wide_codes = flags & 0x04 != 0;
    let ow = if wide_offsets { 4 } else { 2 };
    let code_table = if wide_offsets {
        u32::from_le_bytes(
            b.get(i + glyphs * ow..i + glyphs * ow + 4)?
                .try_into()
                .ok()?,
        ) as usize
    } else {
        usize::from(u16::from_le_bytes([
            *b.get(i + glyphs * ow)?,
            *b.get(i + glyphs * ow + 1)?,
        ]))
    };
    let mut at = i + code_table;
    let mut chars = BTreeSet::new();
    for _ in 0..glyphs {
        let c = if wide_codes {
            let c = u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]);
            at += 2;
            u32::from(c)
        } else {
            let c = *b.get(at)?;
            at += 1;
            u32::from(c)
        };
        if let Some(c) = char::from_u32(c) {
            chars.insert(c);
        }
    }
    Some((name, chars.into_iter().collect()))
}

/// The report's counts for `swf`.
pub fn data(swf: &[u8], input: &Input) -> Data {
    let u = inflate(swf);
    let mut tags = Vec::new();
    if u.len() > 8 {
        let nbits = (u[8] >> 3) as usize;
        walk(
            &u,
            8 + (5 + 4 * nbits).div_ceil(8) + 4,
            u.len(),
            &mut tags,
            None,
        );
    }
    let mut d = Data {
        swf_name: input.swf_name.clone(),
        ..Default::default()
    };
    // Frames: the top level's ShowFrames.
    let top: Vec<&Tag> = tags.iter().filter(|t| t.inner.is_none()).collect();
    let mut from = 0;
    let mut frame = 0usize;
    // Where each top-level frame starts (for DoABC's frame).
    let mut frame_of = Vec::new();
    for t in &top {
        frame_of.push((t.start, frame));
        if t.code == 1 {
            d.frames.push((t.end - from, String::new()));
            from = t.end;
            frame += 1;
        }
    }
    // Scene labels: each scene's first frame.
    let mut starts: Vec<(usize, String)> = Vec::new();
    let mut at = 0usize;
    for (k, name) in input.scenes.iter().enumerate() {
        starts.push((at, name.clone()));
        at += input.scene_frames.get(k).copied().unwrap_or(1).max(1) as usize;
    }
    for (f, name) in &starts {
        if let Some(fr) = d.frames.get_mut(*f) {
            fr.1 = name.clone();
        }
    }
    if let Some(v) = input.as_version {
        let k = input.export_frame.max(1) as usize - 1;
        if let Some(fr) = d.frames.get_mut(k) {
            let mark = format!("AS {v}.0 Classes Export Frame");
            fr.1 = if fr.1.is_empty() {
                format!("({mark})")
            } else {
                format!("{} ({mark})", fr.1)
            };
        }
    }
    // Per owner.
    // Per owner: its shapes', texts' and scripts' bytes.
    type Counts = (Vec<usize>, Vec<usize>, Vec<usize>);
    let mut rows: HashMap<String, Counts> = HashMap::new();
    // Texts by id: owner, bytes.
    let mut texts: Vec<(u16, String, usize)> = Vec::new();
    let mut fonts: Vec<(u16, String, usize, String)> = Vec::new();
    let mut bitmaps = Vec::new();
    let mut tables = 0;
    let mut sounds = Vec::new();
    // The event sounds' highest rate, and whether one is stereo.
    let mut event: Option<(u8, bool)> = None;
    let len = |t: &Tag| t.end - t.start;
    let timeline = |id: Option<u16>| match id.and_then(|i| input.owners.get(&i)) {
        Some(Owner::Timeline(n)) => Some(n.clone()),
        _ => None,
    };
    let mut class_ids = Vec::new();
    for t in &tags {
        if t.code == 56 {
            let b = &u[t.body..t.end];
            let mut i = 2;
            while i + 2 < b.len() {
                let id = u16::from_le_bytes([b[i], b[i + 1]]);
                let e = b[i + 2..]
                    .iter()
                    .position(|&c| c == 0)
                    .map_or(b.len(), |p| i + 2 + p);
                if b[i + 2..e].starts_with(b"__Packages.") {
                    class_ids.push(id);
                }
                i = e + 1;
            }
        }
    }
    let mut classes = 0usize;
    for t in &tags {
        let id = id_of(&u, t);
        match t.code {
            77 => {
                let b = &u[t.body..t.end];
                let text = String::from_utf8_lossy(b.strip_suffix(&[0]).unwrap_or(b)).into_owned();
                d.metadata = Some((len(t), text));
            }
            2 | 22 | 32 | 83 | 46 | 84 => {
                if let Some(n) = timeline(id) {
                    rows.entry(n).or_default().0.push(len(t));
                }
            }
            11 | 33 | 37 | 74 => {
                if let (Some(n), Some(id)) = (timeline(id), id) {
                    match texts.iter_mut().find(|x| x.0 == id) {
                        Some(x) => x.2 += len(t),
                        None => texts.push((id, n, len(t))),
                    }
                }
            }
            48 | 75 => {
                if let (Some(id), Some((name, chars))) = (id, font_info(&u[t.body..t.end])) {
                    let name = input.font_names.get(&id).cloned().unwrap_or(name);
                    fonts.push((id, name, len(t), chars));
                }
            }
            73 | 88 => {
                if let Some(f) = fonts.iter_mut().find(|f| Some(f.0) == id) {
                    f.2 += len(t);
                }
            }
            8 => tables = len(t),
            6 | 21 | 35 | 20 | 36 => {
                if let Some(Owner::Bitmap(n)) = id.and_then(|i| input.owners.get(&i)) {
                    let (original, kind) = input.bitmaps.get(n).cloned().unwrap_or_default();
                    // The shared JPEG tables count with the first bitmap that uses them.
                    let shared = if t.code == 6 {
                        std::mem::take(&mut tables)
                    } else {
                        0
                    };
                    bitmaps.push((n.clone(), len(t) + shared, original, kind));
                }
            }
            14 => {
                if let Some(Owner::Sound(n)) = id.and_then(|i| input.owners.get(&i)) {
                    let b = &u[t.body..t.end];
                    let flags = b.get(2).copied().unwrap_or(0);
                    // An MP3 kept as imported always reads as the default setting.
                    let (flags, f) = if input.native_sounds.contains(n) {
                        (1 << 2, rate_format(1, false, "16 kbps MP3"))
                    } else {
                        (flags, sound_format(flags, b.get(7..).unwrap_or(&[])))
                    };
                    let (rate, stereo) = event.unwrap_or_default();
                    event = Some((rate.max((flags >> 2) & 3), stereo || flags & 1 != 0));
                    sounds.push((n.clone(), len(t), f));
                }
            }
            18 | 45 if d.stream.is_none() => {
                let b = &u[t.body..t.end];
                // The stream's own format, and its first block's MP3 bit rate.
                let first = tags
                    .iter()
                    .find(|x| x.code == 19 && x.start > t.start)
                    .map(|x| &u[x.body..x.end])
                    .unwrap_or(&[]);
                if b.len() >= 2 && !first.is_empty() {
                    d.stream = Some(sound_format(b[1], first.get(4..).unwrap_or(&[])));
                }
            }
            39 | 59 if id.is_some_and(|i| class_ids.contains(&i)) => classes += len(t),
            // A class's export (one name each).
            56 if u
                .get(t.body + 2..t.body + 4)
                .is_some_and(|b| class_ids.contains(&u16::from_le_bytes([b[0], b[1]]))) =>
            {
                classes += len(t);
            }
            _ => {}
        }
    }
    for (_, n, b) in texts {
        rows.entry(n).or_default().1.push(b);
    }
    // Scripts, in the SWF's order.
    let mut found: Vec<(usize, &Script)> = Vec::new();
    let mut used = vec![false; tags.len()];
    for s in &input.scripts {
        let at = tags.iter().enumerate().find_map(|(k, t)| {
            if used[k] {
                return None;
            }
            let body = &u[t.body..t.end];
            let hit = match (s.kind, t.code) {
                (Kind::Frame, 12) => {
                    body == s.find.as_slice() && t.inner == input.symbol_ids.get(&s.owner).copied()
                }
                (Kind::Init, 59) => find_free(body, &s.find, &[]).is_some(),
                (Kind::Handler, 26 | 70 | 34) => find_free(body, &s.find, &[]).is_some(),
                _ => false,
            };
            hit.then_some((k, t.start))
        });
        // One that isn't written (an instance's that goes on into the next keyframe, or a
        // symbol's that isn't published) isn't listed.
        if let Some((k, start)) = at {
            used[k] = true;
            found.push((start, s));
        }
    }
    found.sort_by_key(|f| f.0);
    for (_, s) in &found {
        rows.entry(s.owner.clone()).or_default().2.push(s.bytes);
        d.scripts.push((s.bytes, s.location.clone()));
    }
    // ActionScript 3.0: each DoABC, in its frame.
    for t in &tags {
        if t.code == 82 || t.code == 72 {
            let f = frame_of
                .iter()
                .rev()
                .find(|(s, _)| *s <= t.start)
                .map_or(0, |x| x.1);
            let (scene, first) = starts
                .iter()
                .rev()
                .find(|(s, _)| *s <= f)
                .map(|(s, n)| (n.clone(), *s))
                .unwrap_or_default();
            rows.entry(scene.clone()).or_default().2.push(len(t));
            d.scripts
                .push((len(t), format!("{scene}:Frame {}", f - first + 1)));
        }
    }
    if classes > 0 {
        d.scripts.push((classes, "ActionScript 2.0 Classes".into()));
    }
    for s in &input.scenes {
        let r = rows.get(s).cloned().unwrap_or_default();
        d.scenes.push((s.clone(), r.0, r.1, r.2));
    }
    for s in &input.symbols {
        let r = rows.get(s).cloned().unwrap_or_default();
        d.symbols.push((leaf(s).to_owned(), r.0, r.1, r.2));
    }
    d.fonts = fonts.into_iter().map(|(_, n, b, c)| (n, b, c)).collect();
    let newest = |n: &str| input.newest.iter().position(|x| x == n);
    bitmaps.sort_by_key(|b: &(String, _, _, _)| newest(&b.0));
    sounds.sort_by_key(|s: &(String, _, _)| newest(&s.0));
    for b in &mut bitmaps {
        b.0 = leaf(&b.0).to_owned();
    }
    for s in &mut sounds {
        s.0 = leaf(&s.0).to_owned();
    }
    d.bitmaps = bitmaps;
    // Without an event sound the stream isn't mentioned either.
    match event {
        Some((rate, stereo)) => {
            d.event = Some(rate_format(
                rate,
                stereo,
                &compress_name(input.event_compress),
            ));
        }
        None => d.stream = None,
    }
    d.sounds = sounds;
    d
}

/// A library name without its folders, as the report gives them.
pub fn leaf(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn find_free(u: &[u8], needle: &[u8], taken: &[(usize, usize)]) -> Option<usize> {
    if needle.is_empty() || needle.len() > u.len() {
        return None;
    }
    let mut from = 0;
    while let Some(p) = u[from..].windows(needle.len()).position(|w| w == needle) {
        let a = from + p;
        if !taken.iter().any(|&(s, e)| a < e && s < a + needle.len()) {
            return Some(a);
        }
        from = a + 1;
    }
    None
}

/// The report's text for `d`, with `compressed` bytes of SWF for `uncompressed` bytes.
pub fn text(d: &Data, compressed: usize, uncompressed: usize) -> String {
    let r = compressed as f32 / uncompressed.max(1) as f32;
    let c = |n: usize| ((n as f32) * r).floor() as u64;
    let mut out = String::from("\u{feff}");
    let title = format!("{} Movie Report", d.swf_name);
    // The underline counts the byte order mark too.
    out.push_str(&format!(
        "{title}\n{}\n\n",
        "-".repeat(title.chars().count() + 1)
    ));
    // A table: headers with their minimum widths and whether right-aligned; the last column
    // is left as it is.
    fn table(out: &mut String, heads: &[(&str, usize, bool)], rows: &[Vec<String>]) {
        let n = heads.len();
        let mut w: Vec<usize> = heads
            .iter()
            .map(|(h, min, _)| h.chars().count().max(*min))
            .collect();
        for row in rows {
            for (k, cell) in row.iter().enumerate().take(n - 1) {
                w[k] = w[k].max(cell.chars().count());
            }
        }
        let line = |cells: Vec<String>, out: &mut String| {
            let mut s = String::new();
            for (k, cell) in cells.iter().enumerate() {
                if k + 1 == n {
                    s.push_str(cell);
                } else if heads[k].2 {
                    s.push_str(&format!("{cell:>width$}    ", width = w[k]));
                } else {
                    s.push_str(&format!("{cell:<width$}    ", width = w[k]));
                }
            }
            out.push_str(&s);
            out.push('\n');
        };
        line(
            heads
                .iter()
                .enumerate()
                .map(|(k, h)| {
                    if k + 1 < n {
                        format!("{:<width$}", h.0, width = w[k])
                    } else {
                        h.0.to_owned()
                    }
                })
                .collect(),
            out,
        );
        line(
            heads
                .iter()
                .enumerate()
                .map(|(k, (h, min, _))| {
                    if k + 1 < n {
                        "-".repeat(w[k])
                    } else {
                        "-".repeat(h.chars().count().max(*min))
                    }
                })
                .collect(),
            out,
        );
        for row in rows {
            line(row.clone(), out);
        }
        out.push('\n');
    }
    if let Some((b, v)) = &d.metadata {
        out.push_str("Metadata\n--------\n");
        table(
            &mut out,
            &[("Bytes", 10, true), ("Value", 0, false)],
            &[vec![c(*b).to_string(), v.clone()]],
        );
    }
    let mut total = 0;
    let frames: Vec<Vec<String>> = d
        .frames
        .iter()
        .enumerate()
        .map(|(k, (b, s))| {
            let b = c(*b);
            total += b;
            vec![
                (k + 1).to_string(),
                b.to_string(),
                total.to_string(),
                s.clone(),
            ]
        })
        .collect();
    table(
        &mut out,
        &[
            ("Frame #", 0, true),
            ("Frame Bytes", 0, true),
            ("Total Bytes", 0, true),
            ("Scene", 0, false),
        ],
        &frames,
    );
    let sum = |v: &[usize]| v.iter().map(|&b| c(b)).sum::<u64>().to_string();
    let owners = |rows: &[Row]| -> Vec<Vec<String>> {
        rows.iter()
            .map(|(n, s, t, a)| vec![n.clone(), sum(s), sum(t), format!("{:>18}", sum(a))])
            .collect()
    };
    let heads = |first: &'static str| {
        [
            (first, 0, false),
            ("Shape Bytes", 0, true),
            ("Text Bytes", 0, true),
            ("ActionScript Bytes", 0, true),
        ]
    };
    table(&mut out, &heads("Scene"), &owners(&d.scenes));
    if !d.symbols.is_empty() {
        table(&mut out, &heads("Symbol"), &owners(&d.symbols));
    }
    if !d.fonts.is_empty() {
        let rows: Vec<Vec<String>> = d
            .fonts
            .iter()
            .map(|(n, b, ch)| vec![n.clone(), c(*b).to_string(), ch.clone()])
            .collect();
        table(
            &mut out,
            &[
                ("Font Name", 0, false),
                ("Bytes", 10, true),
                ("Characters", 10, false),
            ],
            &rows,
        );
    }
    if !d.scripts.is_empty() {
        let rows: Vec<Vec<String>> = d
            .scripts
            .iter()
            .map(|(b, l)| vec![c(*b).to_string(), l.clone()])
            .collect();
        table(
            &mut out,
            &[("ActionScript Bytes", 0, true), ("Location", 0, false)],
            &rows,
        );
    }
    if !d.bitmaps.is_empty() {
        let rows: Vec<Vec<String>> = d
            .bitmaps
            .iter()
            .map(|(n, b, o, k)| vec![n.clone(), c(*b).to_string(), o.to_string(), k.clone()])
            .collect();
        table(
            &mut out,
            &[
                ("Bitmap", 0, false),
                ("Compressed", 10, true),
                ("Original", 10, true),
                ("Compression", 0, false),
            ],
            &rows,
        );
    }
    if let Some(s) = &d.stream {
        out.push_str(&format!("Stream Sound: {s}\n\n"));
    }
    if let Some(s) = &d.event {
        out.push_str(&format!("Event Sounds: {s}\n\n\n"));
    }
    if !d.sounds.is_empty() {
        let rows: Vec<Vec<String>> = d
            .sounds
            .iter()
            .map(|(n, b, f)| vec![n.clone(), c(*b).to_string(), f.clone()])
            .collect();
        table(
            &mut out,
            &[
                ("Sound name", 0, false),
                ("Bytes", 10, true),
                ("Format", 0, false),
            ],
            &rows,
        );
    }
    out.push_str("\n\n\n");
    out
}
