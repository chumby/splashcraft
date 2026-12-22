//! The `Contents` stream: the scenes, the library (symbols and media) and the document's
//! settings. Layouts measured from the FLA v10 probes against their XFL and checked on the
//! corpus against the published SWFs (`docs/binary-fla.md`; prototype
//! `tools/flabin/contents.py`).

use crate::archive::{Reader, Result, Table, Tag, utf16};

/// A scene or a symbol (`CDocumentPage`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub version: u8,
    /// Its stream: `P 1 1794596764`, `Page 1`, `S 2 1794596744`, `Symbol 2`.
    pub stream: String,
    pub name: String,
    /// A symbol's number (0 for a scene).
    pub id: u32,
    /// 0 graphic, 1 button, 2 movie clip.
    pub kind: u8,
    pub folder: String,
    /// Its library folder ([`ItemId::NONE`] at the root) and its own id.
    pub parent: ItemId,
    pub item_id: ItemId,
    /// Linkage: exported for ActionScript, its identifier.
    pub linkage: Option<String>,
    /// Its ActionScript 2.0 class (`linkageClassName`).
    pub linkage_class: Option<String>,
    /// A component symbol's parameters (FLA v6-era components; empty otherwise).
    pub parameters: Vec<Parameter>,
    /// The component's live preview SWF.
    pub live_preview: Option<Embedded>,
    /// The component's custom UI SWF (the Component Inspector's panel).
    pub custom_ui: Option<Embedded>,
    /// Marked as a component (FLA v9, v10: the component byte, a custom icon or a required
    /// version); older files' components are known by their parameters or live preview.
    pub component: bool,
    /// A component's `displayAsComponent` (the component byte: FLA v9, v10; 0 in FLA v8).
    pub display_as_component: bool,
    /// A component's `parametersAreLocked` (set in ordinary symbols too).
    pub parameters_locked: bool,
    /// A component's `editFrameIndex`, 1-based (FLA v9, v10; 1 in older files).
    pub edit_frame: u32,
    /// The 5 bytes after the linkage strings: see [`in_first_frame`].
    pub linkage_flags: [u8; 5],
    /// A component's required minimum Player and ActionScript versions (FLA v9, v10).
    pub required: (u32, u32),
    /// The symbol's `lastUniqueIdentifier` (FLA v9, v10; 0 when none): any symbol, not only
    /// components.
    pub last_unique_id: u32,
    /// The record's last run (FLA v8: 20 bytes, FLA v9/v10: 29), whose start holds the
    /// 9-slice guides: see [`Page::scale_grid`].
    pub tail: Vec<u8>,
}

impl Page {
    /// The 9-slice guides (`left top right bottom`, twips): the last run starts with `u32`
    /// 1 (enabled), then right, left, bottom and top as `s32` twips (corpus: OrbPhotos'
    /// guides match its SWF's DefineScalingGrid).
    pub fn scale_grid(&self) -> Option<[i32; 4]> {
        let t = self.tail.get(..20)?;
        let v = |i: usize| i32::from_le_bytes(t[i..i + 4].try_into().unwrap_or_default());
        (v(0) == 1).then(|| [v(8), v(16), v(4), v(12)])
    }
}

/// A SWF kept in a component symbol, and the file it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Embedded {
    pub file: String,
    pub swf: Vec<u8>,
}

/// A media item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Media {
    pub class: MediaClass,
    pub version: u8,
    /// Its stream (`M 1 …` / `Media 1`): byte for byte the XFL `bin/*.dat`.
    pub stream: String,
    pub name: String,
    pub number: u16,
    pub path: String,
    pub linkage: Option<String>,
    /// Its ActionScript 2.0 class (`linkageClassName`).
    pub linkage_class: Option<String>,
    /// Its library folder ([`ItemId::NONE`] at the root) and its own id.
    pub parent: ItemId,
    pub item_id: ItemId,
    /// The 5 bytes after the linkage strings: see [`in_first_frame`].
    pub linkage_flags: [u8; 5],
}

/// Whether an item exported for ActionScript is exported in the first frame, from its linkage
/// flags: byte 0 holds 1 export for ActionScript, 4 export in first frame (`05` usually; `01` in
/// the Video common library's symbols, which legacy 5.5 saves with
/// `linkageExportInFirstFrame="false"`); byte 1 is 2 (FLA v8 and later; older files have zeros:
/// first frame).
pub fn in_first_frame(flags: [u8; 5]) -> bool {
    flags[1] != 2 || flags[0] & 4 != 0
}

/// A library item's id: XFL's `itemID` (`3eabfdde-00007e6e`, the two `u32`s in hex).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ItemId(pub u32, pub u32);

impl ItemId {
    /// No item: the parent of an item at the library's root.
    pub const NONE: ItemId = ItemId(0, 0);
}

impl std::fmt::Display for ItemId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:08x}-{:08x}", self.0, self.1)
    }
}

/// A library folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Its own name (not the path).
    pub name: String,
    pub parent: ItemId,
    pub id: ItemId,
    /// Open in the Library panel.
    pub expanded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaClass {
    Sound(SoundFormat),
    Bitmap {
        smoothing: bool,
        quality: u16,
        /// 0 as the publish settings say (or the imported JPEG), 1 lossless, 2 its own quality.
        compression: u8,
        /// The imported JPEG's length, 0 for other files.
        jpeg: u32,
    },
    /// A video item (FLA v8 and later); `tail` is its last 5 bytes (byte 1 is 0 or 1).
    Video {
        tail: [u8; 5],
    },
    /// A compiled clip (`CSwfPage`: a v2 component or an imported SWC).
    CompiledClip(CompiledClip),
}

/// A compiled clip's definition (docs/binary-fla.md "Compiled clips").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledClip {
    /// The ActionScript class (`mx.controls.ComboBox`).
    pub class: String,
    /// The compiled SWF.
    pub swf: Vec<u8>,
    pub parameters: Vec<Parameter>,
    /// The component's catalog XML (`classProperties`).
    pub catalog: String,
    /// The root symbol's linkage name.
    pub root: String,
    /// right, left, bottom, top in twips (left and top 0 in the corpus).
    pub rect: [i32; 4],
    pub player_version: u32,
    pub as_version: u32,
}

/// A component parameter (`<Inspectable>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub variable: String,
    pub category: String,
    pub verbose: bool,
    /// 1 Default, 2 Array, 4 List, 5 String, 6 Number, 7 Boolean, 9 Color, …
    pub kind: u8,
    /// The value, or a List's choices.
    pub values: Vec<String>,
    /// A List's default choice.
    pub selected: u8,
}

/// A sound item's format block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundFormat {
    /// The SWF sound format byte (rate, bits, channels; codec 2 for imported MP3).
    pub format: u8,
    pub samples: u32,
    /// `None`: the item's compression is Default.
    pub export: Option<(u16, u16)>,
    /// Bytes of MP3 at the start of the media stream (imported MP3).
    pub mp3_bytes: u32,
    /// Use the imported MP3's quality.
    pub native: bool,
    pub cached_samples: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Contents {
    pub version: u8,
    pub scenes: Vec<Page>,
    pub symbols: Vec<Page>,
    pub media: Vec<Media>,
    /// The library's folders, in the file's order (parents not necessarily first).
    pub folders: Vec<Folder>,
    /// left, right, top, bottom in twips.
    pub stage: [i32; 4],
    /// RGBA.
    pub background: [u8; 4],
    pub frame_rate: u16,
}

impl Contents {
    pub fn width(&self) -> i32 {
        (self.stage[1] - self.stage[0]) / 20
    }

    pub fn height(&self) -> i32 {
        (self.stage[3] - self.stage[2]) / 20
    }
}

/// Byte runs and CStrings (`S`) of a scene or symbol record after its folder, the same in
/// FLA v9 and v10 (the last run, 29 bytes, is read separately).
const PAGE_TAIL: &[usize] = &[
    41, S, S, S, 5, S, S, 21, S, 5, S, S, P13, S, S, S, 5, S, S, 21, S, C5, S, D12, S, 1, S, 9, S,
    W5, S, W4, S, P4, S, 4, I, F8, S, V8, S, S, E4, S,
];
/// The same for FLA v8 (page version 23): the end differs (its last run, 20 bytes, is read
/// separately).
const PAGE_TAIL_8: &[usize] = &[
    41, S, S, S, 5, S, S, 21, S, 5, S, S, P13, S, S, S, 5, S, S, 21, S, C5, S, D12, S, 1, S, 9, S,
    W5, S, W4, S, P4, S, 4, I, 4, S, S, 4, S,
];
/// FLA v7 (page version 22); nothing follows it.
const PAGE_TAIL_MX04: &[usize] = &[
    41, S, S, S, 5, S, S, 25, S, S, P13, S, S, S, 5, S, S, 25, S, 12, S, 1, S, 9, S, W5, S, W4, S,
    P4, S, 8, S, S, 4, S,
];
/// FLA v6 (page version 17): ANSI strings; 107 bytes after the import strings when no
/// component is defined (the lists empty, no live preview).
const PAGE_TAIL_MX: &[usize] = &[
    41, S, S, 5, S, S, 24, S, S, P0, 43, P0, 5, 1, S, W0, 12, S, 4,
];
/// The media items' shared run after the import path.
const MEDIA_BASE: &[usize] = &[41, S, S, S, 5, S, S, 21, S];
const S: usize = usize::MAX;
/// A component parameter list, then 13 bytes (an empty list and 13 bytes, 18 in all, in a
/// symbol that isn't a component).
const P13: usize = usize::MAX - 1;
/// The same, then 4 bytes.
const P4: usize = usize::MAX - 2;
/// A component's live preview: `u32` length and a SWF, then 5 bytes (the CString before
/// it is its file).
const W5: usize = usize::MAX - 3;
/// A component's custom UI: `u32` length and a SWF, then 4 bytes (the CString before it is
/// its file).
const W4: usize = usize::MAX - 6;
/// A component parameter list alone.
const P0: usize = usize::MAX - 4;
/// 5 bytes: byte 1 is set in a component symbol (FLA v9, v10; FLA v8 has 0 there).
const C5: usize = usize::MAX - 7;
/// `u32` custom icon flag: when set, a bitmap item's fields and its pixels follow (as in a
/// compiled clip).
const I: usize = usize::MAX - 8;
/// A component's required minimum Player and ActionScript versions (`u32` each).
const V8: usize = usize::MAX - 9;
/// `u32`: the symbol's `lastUniqueIdentifier` (0 when none).
const E4: usize = usize::MAX - 10;
/// A live preview alone.
const W0: usize = usize::MAX - 5;
/// 12 bytes: `u32` (25 in legacy 5.5's Video components, 0 in other symbols; it doesn't make a
/// component), `u32` parameters locked (1 in ordinary symbols too), `u32`.
const D12: usize = usize::MAX - 11;
/// 8 bytes (FLA v9, v10): `u32`, `u32` the component's edit frame (1-based).
const F8: usize = usize::MAX - 12;

fn stream_name(r: &mut Reader<'_>) -> Result<String> {
    let n = r.u8()? as usize;
    Ok(utf16(r.raw(2 * n)?))
}

/// What an item's template holds.
#[derive(Default)]
struct Base {
    /// The linkage identifier: the first CString after the shared 41-byte run, when byte 37
    /// of that run (export for ActionScript) is set.
    linkage: Option<String>,
    /// The linkage class: the third CString (the second is the runtime sharing URL;
    /// checkers.fla: `startView`, ``, `views.Registration`).
    linkage_class: Option<String>,
    /// A component's parameters (both lists).
    parameters: Vec<Parameter>,
    live_preview: Option<Embedded>,
    custom_ui: Option<Embedded>,
    component: bool,
    display_as_component: bool,
    parameters_locked: bool,
    edit_frame: u32,
    /// The 5 bytes after the linkage identifier, URL and class.
    linkage_flags: [u8; 5],
    required: (u32, u32),
    last_unique_id: u32,
    /// From the 41-byte run: `u32` 1, `u32` 5 or 6, `u32` 1, the parent folder's id,
    /// `u32` 1, the item's own id.
    parent: ItemId,
    id: ItemId,
}

fn item_id(b: &[u8], at: usize) -> ItemId {
    let u = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    ItemId(u(at), u(at + 4))
}

/// Reads a template (`n` bytes, `S` a CString, the other markers as described at them).
fn template(r: &mut Reader<'_>, t: &[usize]) -> Result<Base> {
    let mut base = Base {
        edit_frame: 1,
        ..Base::default()
    };
    let mut exported = false;
    let mut strings = 0;
    let mut last = String::new();
    for &n in t {
        if n == P13 || n == P4 || n == P0 {
            // The second list repeats the first (Buttons.fla's components).
            let ps = parameters(r)?;
            if base.parameters.is_empty() {
                base.parameters = ps;
            }
            r.skip(match n {
                P13 => 13,
                P4 => 4,
                _ => 0,
            })?;
        } else if n == W5 || n == W4 || n == W0 {
            let len = r.u32()? as usize;
            let swf = r.raw(len)?;
            r.skip(match n {
                W5 => 5,
                W4 => 4,
                _ => 0,
            })?;
            if len > 0 {
                let e = Some(Embedded {
                    file: std::mem::take(&mut last),
                    swf: swf.to_vec(),
                });
                if n == W4 {
                    base.custom_ui = e;
                } else {
                    base.live_preview = e;
                }
            }
        } else if n == C5 {
            base.display_as_component = r.raw(5)?[1] != 0;
            base.component |= base.display_as_component;
        } else if n == D12 {
            r.u32()?;
            base.parameters_locked = r.u32()? != 0;
            r.u32()?;
        } else if n == F8 {
            r.u32()?;
            base.edit_frame = r.u32()?;
        } else if n == I {
            if r.u32()? != 0 {
                // A custom icon makes a component.
                base.component = true;
                media(r, Kind::Bitmap, Era::Later)?;
                lossless(r)?;
            }
        } else if n == V8 {
            base.required = (r.u32()?, r.u32()?);
            // So does a required Player or ActionScript version.
            base.component |= base.required != (0, 0);
        } else if n == E4 {
            base.last_unique_id = r.u32()?;
        } else if n == S {
            let s = r.cstr()?;
            if strings == 0 && exported && !s.is_empty() {
                base.linkage = Some(s.clone());
            }
            if strings == 2 && exported && !s.is_empty() {
                base.linkage_class = Some(s.clone());
            }
            strings += 1;
            last = s;
        } else {
            let run = r.raw(n)?;
            if n == 5 && strings == 3 {
                base.linkage_flags = run.try_into().unwrap_or_default();
            }
            if strings == 0 && n == 41 {
                exported = run[37] != 0;
                base.parent = item_id(run, 12);
                base.id = item_id(run, 24);
            }
        }
    }
    Ok(base)
}

fn page(r: &mut Reader<'_>) -> Result<Page> {
    let version = r.u8()?;
    if version < 0x16 && version != 0x11 {
        r.p -= 1;
        return r.stop(format!("page version {version} not understood"));
    }
    let stream = if version == 0x11 {
        r.cstr()?
    } else {
        stream_name(r)?
    };
    let name = r.cstr()?;
    let id = r.u32()?;
    let kind = r.u8()?;
    let folder = r.cstr()?;
    let mut tail = Vec::new();
    let base = if version == 0x11 {
        template(r, PAGE_TAIL_MX)?
    } else if version == 0x16 {
        template(r, PAGE_TAIL_MX04)?
    } else if version == 0x17 {
        let l = template(r, PAGE_TAIL_8)?;
        tail = r.raw(20)?.to_vec();
        l
    } else {
        let l = template(r, PAGE_TAIL)?;
        tail = r.raw(29)?.to_vec();
        if version >= 0x19 {
            r.skip(2)?;
        }
        l
    };
    Ok(Page {
        version,
        stream,
        name,
        id,
        kind,
        folder,
        parent: base.parent,
        item_id: base.id,
        linkage: base.linkage,
        linkage_class: base.linkage_class,
        parameters: base.parameters,
        live_preview: base.live_preview,
        custom_ui: base.custom_ui,
        component: base.component,
        display_as_component: base.display_as_component,
        parameters_locked: base.parameters_locked,
        edit_frame: base.edit_frame,
        linkage_flags: base.linkage_flags,
        required: base.required,
        last_unique_id: base.last_unique_id,
        tail,
    })
}

/// Which application version saved a `Contents` stream, where its media items differ.
#[derive(Clone, Copy, PartialEq)]
enum Era {
    /// FLA v6 (Contents 0x29): ANSI names, a shorter base, no CString after a sound.
    V6,
    /// FLA v7 (0x38): the base without its last CString and the byte after it.
    V7,
    /// FLA v8 and later.
    Later,
}

/// FLA v6's media base after the import path.
const MEDIA_BASE_V6: &[usize] = &[41, S, S, 5, S, S, 20];

/// A component parameter list (compiled clips and their instances): `u8` 2, `u32` count,
/// the parameters.
pub(crate) fn parameters(r: &mut Reader<'_>) -> Result<Vec<Parameter>> {
    if r.u8()? != 2 {
        r.p -= 1;
        return r.stop("component parameters not understood");
    }
    let n = r.u32()?;
    if n > 1000 {
        return r.stop(format!("{n} parameters"));
    }
    let mut parameters = Vec::new();
    for _ in 0..n {
        parameters.push(parameter(r)?);
    }
    Ok(parameters)
}

/// One parameter. Its mark is 3, or 1 for FLA v6's, which have no type after each value and no
/// category or verbose; its version is 1 (FLA v6), 5 (corpus TwcConfig, AstroData: no type after
/// each value, no u32 after them, an empty variable), 7 (FLA v7's components: no u32 after the
/// values) or 8. One of another mark or version is read as the first of these layouts that fits,
/// rather than the whole document refused.
fn parameter(r: &mut Reader<'_>) -> Result<Parameter> {
    let start = r.p;
    let mark = r.u8()?;
    r.cstr()?;
    let version = r.u8()?;
    r.p = start;
    if matches!((mark, version), (1, 1) | (3, 5 | 7 | 8)) {
        return parameter_as(r, version).map(|(p, _)| p);
    }
    for layout in [8, 7, 5, 1] {
        r.p = start;
        if let Ok((p, verbose)) = parameter_as(r, layout)
            && verbose <= 1
            && fits(&p)
            // Another parameter's mark, or what follows the list: small numbers.
            && r.b.get(r.p).is_none_or(|b| *b <= 8)
        {
            return Ok(p);
        }
    }
    r.p = start;
    r.stop(format!(
        "a parameter not understood ({mark}, version {version:#x})"
    ))
}

/// Whether `p` can be what was saved: a name, a type there is, and texts without control
/// characters.
fn fits(p: &Parameter) -> bool {
    let text = |s: &String| !s.chars().any(|c| c.is_control() && !"\r\n\t".contains(c));
    !p.name.is_empty()
        && p.kind <= 16
        && [&p.name, &p.variable, &p.category].into_iter().all(text)
        && p.values.iter().all(text)
}

/// A parameter in version `layout`'s layout, whatever its mark and version say, and its verbose
/// as saved.
fn parameter_as(r: &mut Reader<'_>, layout: u8) -> Result<(Parameter, u32)> {
    r.u8()?;
    let name = r.cstr()?;
    let head = r.raw(15)?;
    let (kind, count, selected) = (head[1], head[3], head[7]);
    let mut values = Vec::new();
    for _ in 0..count {
        values.push(r.cstr()?);
        if matches!(layout, 7 | 8) {
            r.u16()?; // the type again
        }
    }
    if layout == 8 {
        r.u32()?;
    }
    let mut variable = r.cstr()?;
    if variable.is_empty() {
        variable = name.clone();
    }
    r.skip(17)?; // 0 and a GUID
    let (category, verbose) = if layout == 1 {
        (String::new(), 0)
    } else {
        (r.cstr()?, r.u32()?)
    };
    let p = Parameter {
        name,
        variable,
        category,
        verbose: verbose != 0,
        kind,
        values,
        selected,
    };
    Ok((p, verbose))
}

/// A compiled clip after the media base (corpus: v2 components saved by FLA v8 to FLA v10).
fn compiled_clip(r: &mut Reader<'_>, era: Era) -> Result<CompiledClip> {
    // FLA v7 (MX 2004, the corpus's xmlrpc_tests.fla): one byte fewer here.
    r.skip(if era == Era::V7 { 9 } else { 10 })?;
    r.cstr()?; // the linkage identifier again (FLA v7: the component's description)
    r.skip(12)?;
    let class = r.cstr()?;
    r.u8()?;
    r.cstr()?; // the SWF's temporary file when it was made
    let n = r.u32()? as usize;
    let swf = r.raw(n)?.to_vec();
    r.skip(5)?;
    r.cstr()?;
    r.skip(9)?;
    r.cstr()?;
    r.skip(8)?;
    r.cstr()?;
    let parameters = parameters(r)?;
    r.u32()?;
    let catalog = r.cstr()?;
    r.u32()?;
    if r.u32()? != 0 {
        // The component's icon: a bitmap item's fields, then its pixels.
        media(r, Kind::Bitmap, era)?;
        lossless(r)?;
    }
    // FLA v7: a byte, then the root name (FLA v8: 8 bytes, a string, 9 bytes first).
    let root = if era == Era::V7 {
        r.skip(1)?;
        r.cstr()?
    } else {
        r.skip(8)?;
        r.cstr()?;
        r.skip(9)?;
        r.cstr()?
    };
    let rect = [r.s32()?, r.s32()?, r.s32()?, r.s32()?];
    dependency(r, 0)?;
    // FLA v7 ends here; its clip's player version is its SWF's, its ActionScript 2.
    let (player_version, as_version) = if era == Era::V7 {
        (u32::from(swf.get(3).copied().unwrap_or(7)), 2)
    } else {
        r.u32()?;
        let player = r.u32()?;
        let as_version = r.u32()?;
        r.u32()?;
        r.cstr()?;
        (player, as_version)
    };
    Ok(CompiledClip {
        class,
        swf,
        parameters,
        catalog,
        root,
        rect,
        player_version,
        as_version,
    })
}

/// A lossless 32-bit bitmap's data inline (the `bin/*.dat` layout: header, chunked zlib).
fn lossless(r: &mut Reader<'_>) -> Result<()> {
    if r.u16()? != 0x0503 {
        r.p -= 2;
        return r.stop("an icon not lossless 32-bit");
    }
    r.skip(23)?;
    if r.u8()? == 0 {
        return r.stop("an uncompressed icon");
    }
    loop {
        let n = r.u16()?;
        if n == 0 {
            return Ok(());
        }
        r.skip(usize::from(n))?;
    }
}

/// A compiled clip's symbol dependency node: `u8 4`, id, SWF name, `u32` time, `u32`, then
/// three lists (`u32` count; the first of (key CString, node), the others of nodes), and
/// two CStrings.
fn dependency(r: &mut Reader<'_>, depth: u32) -> Result<()> {
    if depth > 64 {
        return r.stop("dependencies nested too deep");
    }
    if r.u8()? != 4 {
        r.p -= 1;
        return r.stop("a dependency not understood");
    }
    r.cstr()?;
    r.cstr()?;
    r.skip(8)?;
    for list in 0..3 {
        let n = r.u32()?;
        if n > 10_000 {
            return r.stop(format!("{n} dependencies"));
        }
        for _ in 0..n {
            if list == 0 {
                r.cstr()?;
            }
            dependency(r, depth + 1)?;
        }
    }
    r.cstr()?;
    r.cstr()?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Sound,
    Bitmap,
    Video,
    CompiledClip,
}

/// A media item.
fn media(r: &mut Reader<'_>, kind: Kind, era: Era) -> Result<Media> {
    let version = r.u8()?;
    let stream = if era == Era::V6 {
        r.cstr()?
    } else {
        stream_name(r)?
    };
    let name = r.cstr()?;
    let number = r.u16()?;
    let path = r.cstr()?;
    let base = template(
        r,
        match era {
            Era::V6 => MEDIA_BASE_V6,
            Era::V7 => &MEDIA_BASE[..MEDIA_BASE.len() - 1],
            Era::Later => MEDIA_BASE,
        },
    )?;
    let class = if kind == Kind::CompiledClip {
        if era == Era::V6 {
            return r.stop("a compiled clip before FLA v7");
        }
        MediaClass::CompiledClip(compiled_clip(r, era)?)
    } else if kind == Kind::Video {
        if era != Era::Later {
            return r.stop("a video item before FLA v8");
        }
        MediaClass::Video {
            tail: r.raw(5)?.try_into().unwrap_or_default(),
        }
    } else if kind == Kind::Sound {
        // The format block: FLA v8's has one more byte in front.
        let lead = usize::from(era == Era::Later);
        let mut f = vec![0];
        f.extend_from_slice(r.raw(26 + lead)?.get(lead..).unwrap_or(&[]));
        let u16_at = |o: usize| u16::from_le_bytes([f[o], f[o + 1]]);
        let u32_at = |o: usize| u32::from_le_bytes([f[o], f[o + 1], f[o + 2], f[o + 3]]);
        let export = (u16_at(12), u16_at(14));
        if era != Era::V6 {
            r.cstr()?;
        }
        if era == Era::Later {
            r.u32()?;
        }
        MediaClass::Sound(SoundFormat {
            format: f[6],
            samples: u32_at(8),
            export: (export != (0xFFFF, 0xFFFF)).then_some(export),
            mp3_bytes: u32_at(16),
            native: f[20] != 0,
            cached_samples: u32_at(23),
        })
    } else {
        // Checked on the chumby control panel's source files against legacy 5.5 document merged
        // from them (575 bitmaps). Older files lack the first byte.
        if era == Era::Later {
            r.u8()?;
        }
        r.u32()?;
        r.u8()?;
        let compression = r.u8()?;
        let quality = u16::from(r.u8()?);
        let smoothing = r.u8()? != 0;
        let jpeg = r.u32()?;
        if version >= 7 {
            r.u8()?; // one corpus file: the stage follows one byte later
        }
        MediaClass::Bitmap {
            smoothing,
            quality,
            compression,
            jpeg,
        }
    };
    Ok(Media {
        class,
        version,
        stream,
        name,
        number,
        path,
        linkage: base.linkage,
        linkage_class: base.linkage_class,
        parent: base.parent,
        item_id: base.id,
        linkage_flags: base.linkage_flags,
    })
}

enum Item {
    Page(Page),
    Media(Media),
}

/// A folder record's run after its 37-byte base, by era.
const FOLDER_TAIL_V6: &[usize] = &[S, S, 5, S, S, 20];
const FOLDER_TAIL_V7: &[usize] = &[S, S, S, 5, S, S, 21];
const FOLDER_TAIL: &[usize] = &[S, S, S, 5, S, S, 21, S, 1];

/// A folder record: `u32` 4 (FLA v6: 3), CString name, then the item base without its
/// leading `u32` 1 (37 bytes: `u32` 5 or 6, `u32` 1, the parent's id, `u32` 1, its own id,
/// `u32` expanded, `u32` 7 (FLA v6: 3), `u8`) and the era's run.
fn folder(r: &mut Reader<'_>, era: Era) -> Result<Folder> {
    let tag = if era == Era::V6 { 3 } else { 4 };
    if r.u32()? != tag {
        return r.stop("not a folder");
    }
    let name = r.cstr()?;
    let base = r.raw(37)?;
    if !matches!(base[..8], [5 | 6, 0, 0, 0, 1, 0, 0, 0]) {
        return r.stop("folder base not understood");
    }
    template(
        r,
        match era {
            Era::V6 => FOLDER_TAIL_V6,
            Era::V7 => FOLDER_TAIL_V7,
            Era::Later => FOLDER_TAIL,
        },
    )?;
    Ok(Folder {
        name,
        parent: item_id(base, 8),
        id: item_id(base, 20),
        expanded: item_id(base, 28).0 != 0,
    })
}

/// The library's folders. They follow the settings and the publish key/values, after
/// data not read yet: `u32` 1, `u32` count, the records. Found by looking for the first
/// such list whose records all read (every corpus file that has folder records has one
/// list, its count right; docs/binary-fla.md "Library folders").
fn folders(b: &[u8], from: usize, era: Era) -> Vec<Folder> {
    let tag: &[u8] = if era == Era::V6 {
        &[3, 0, 0, 0]
    } else {
        &[4, 0, 0, 0]
    };
    for p in from..b.len().saturating_sub(12) {
        if b[p..p + 4] != [1, 0, 0, 0] || &b[p + 8..p + 12] != tag {
            continue;
        }
        let n = u32::from_le_bytes([b[p + 4], b[p + 5], b[p + 6], b[p + 7]]);
        if !(1..=10_000).contains(&n) {
            continue;
        }
        let mut r = Reader::new(b);
        r.p = p + 8;
        let list: Result<Vec<Folder>> = (0..n).map(|_| folder(&mut r, era)).collect();
        if let Ok(list) = list {
            return list;
        }
    }
    Vec::new()
}

fn object(r: &mut Reader<'_>, t: &mut Table, era: Era) -> Result<Option<Item>> {
    let at = r.p;
    let name = match t.read_tag(r)? {
        Tag::Null => return Ok(None),
        Tag::Ref(i) => {
            r.p = at;
            return r.stop(format!("object reference {i} in a library list"));
        }
        Tag::New(name) => name,
    };
    r.stack.push(name.clone());
    let item = match name.as_str() {
        "CDocumentPage" => Item::Page(page(r)?),
        "CMediaSound" => Item::Media(media(r, Kind::Sound, era)?),
        "CMediaBits" => Item::Media(media(r, Kind::Bitmap, era)?),
        "CMediaVideoStream" => Item::Media(media(r, Kind::Video, era)?),
        "CSwfPage" => Item::Media(media(r, Kind::CompiledClip, era)?),
        _ => {
            r.p = at;
            r.stack.pop();
            return r.stop(format!("unknown item class {name}"));
        }
    };
    r.stack.pop();
    Ok(Some(item))
}

fn pages(r: &mut Reader<'_>, t: &mut Table, era: Era) -> Result<Vec<Page>> {
    let mut out = Vec::new();
    while let Some(i) = object(r, t, era)? {
        match i {
            Item::Page(p) => out.push(p),
            Item::Media(_) => return r.stop("media in a page list"),
        }
    }
    Ok(out)
}

/// Reads the `Contents` stream up to the document's frame rate.
pub fn read(b: &[u8]) -> Result<Contents> {
    let mut r = Reader::new(b);
    // The header: the version byte, a byte, then zeros up to the first scene's class tag
    // (its length varies within a version; not understood yet).
    const FIRST: &[u8] = b"\xff\xff\x01\x00\x0d\x00CDocumentPage";
    let h = b
        .windows(FIRST.len())
        .take(64)
        .position(|w| w == FIRST)
        .filter(|&h| h >= 2 && b[2..h].iter().all(|&x| x == 0));
    let Some(h) = h else {
        return r.stop("Contents header not understood");
    };
    let version = b[0];
    r.skip(h)?;
    let mut t = Table::default();
    let era = match version {
        0x29 => Era::V6,
        0x38 => Era::V7,
        _ => Era::Later,
    };
    let scenes = pages(&mut r, &mut t, era)?;
    r.u16()?; // next scene number
    r.u16()?;
    r.u16()?;
    let symbols = pages(&mut r, &mut t, era)?;
    r.u16()?; // next symbol number
    let mut media = Vec::new();
    while let Some(i) = object(&mut r, &mut t, era)? {
        match i {
            Item::Media(m) => media.push(m),
            Item::Page(_) => return r.stop("a page in the media list"),
        }
    }
    r.u16()?; // next media number
    r.u16()?;
    r.u8()?;
    let stage = [r.s32()?, r.s32()?, r.s32()?, r.s32()?];
    let p = r.p;
    let at = |o: usize| b.get(p + o).copied();
    let (Some(r0), Some(g), Some(bl), Some(a), Some(f0), Some(f1)) =
        (at(37), at(38), at(39), at(40), at(47), at(48))
    else {
        r.p = b.len();
        return r.stop("settings cut short");
    };
    // A misread (an item longer than its template, such as a component symbol, whose zeros read as
    // a list's end) shows here: legacy 5.5's stage is 1.2880 px, its rate 1.120 fps.
    let (w, h) = (stage[1] - stage[0], stage[3] - stage[2]);
    let rate = u16::from_le_bytes([f0, f1]);
    if stage[0] != 0
        || stage[2] != 0
        || !(20..=57_600).contains(&w)
        || !(20..=57_600).contains(&h)
        || !(1..=120).contains(&rate)
    {
        r.p = p - 16;
        return r.stop(format!(
            "settings not understood (stage {stage:?}, {rate} fps)"
        ));
    }
    let folders = folders(b, p + 49, era);
    Ok(Contents {
        version,
        scenes,
        symbols,
        media,
        folders,
        stage,
        background: [r0, g, bl, a],
        frame_rate: u16::from_le_bytes([f0, f1]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page record's last run: OrbPhotos' `infoBar_mc` (guides 1525.4575 × 300.900 twips, as its
    /// SWF's DefineScalingGrid) and a symbol without guides (legacy 5.5's "none" value on each
    /// side).
    #[test]
    fn scale_grid_from_the_last_run() {
        let page = |tail: &str| Page {
            version: 0x18,
            stream: String::new(),
            name: String::new(),
            id: 0,
            kind: 2,
            folder: String::new(),
            parent: ItemId::NONE,
            item_id: ItemId::NONE,
            linkage: None,
            linkage_class: None,
            parameters: Vec::new(),
            live_preview: None,
            custom_ui: None,
            component: false,
            display_as_component: false,
            parameters_locked: false,
            edit_frame: 1,
            linkage_flags: [0; 5],
            required: (0, 0),
            last_unique_id: 0,
            tail: (0..tail.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&tail[i..i + 2], 16).unwrap())
                .collect(),
        };
        let p = page("01000000df110000f5050000840300002c010000000000000000000000");
        assert_eq!(p.scale_grid(), Some([1525, 300, 4575, 900]));
        let p = page("00000000000000800000008000000080000000800140060000006b040000");
        assert_eq!(p.scale_grid(), None);
    }

    /// moonphase.fla (FLA v9): its two folders, "moon widget/MoonParts", both open, after a few
    /// bytes that aren't a list (legacy 5.5's save: the same paths, ids and isExpanded).
    #[test]
    fn moonphase_folders() {
        let hex = concat!(
            "0100000004000000",
            "010000000200000004000000fffeff094d006f006f006e00500061007200740073000600000001000000276283420e61",
            "0000010000007100ac3eb2930000010000000700000000fffeff00fffeff00fffeff000002000000fffeff00fffeff00",
            "00c0da83000000000100000000000000ffffffff00fffeff000004000000fffeff0b6d006f006f006e00200077006900",
            "64006700650074000600000001000000000000000000000001000000276283420e610000010000000700000000fffeff",
            "00fffeff00fffeff000002000000fffeff00fffeff0000c0da83000000000100000000000000ffffffff00fffeff0000",
            "00000001"
        );
        let b: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let f = folders(&b, 0, Era::Later);
        let widget = ItemId(0x4283_6227, 0x610e);
        assert_eq!(
            f,
            vec![
                Folder {
                    name: "MoonParts".into(),
                    parent: widget,
                    id: ItemId(0x3eac_0071, 0x93b2),
                    expanded: true,
                },
                Folder {
                    name: "moon widget".into(),
                    parent: ItemId::NONE,
                    id: widget,
                    expanded: true,
                },
            ]
        );
        assert_eq!(f[0].id.to_string(), "3eac0071-000093b2");
        assert!(folders(&b[..b.len() - 40], 0, Era::Later).is_empty());
    }

    /// Linkage flags as the corpus has them (05 usually, 01 in the Video common library, zeros in
    /// older files) and legacy 5.5's linkageExportInFirstFrame for them.
    #[test]
    fn export_in_first_frame() {
        assert!(in_first_frame([5, 2, 0, 0, 0]));
        assert!(!in_first_frame([1, 2, 0, 0, 0]));
        assert!(in_first_frame([0, 0, 0, 0, 0]));
    }
}

#[cfg(test)]
mod parameter_tests {
    use super::*;

    /// A list of two parameters of `version`, saved in `layout`'s way, then a mark.
    fn list(version: u8, layout: u8) -> Vec<u8> {
        let s = |b: &mut Vec<u8>, t: &str| {
            b.push(t.len() as u8);
            b.extend(t.as_bytes());
        };
        let mut b = vec![2, 2, 0, 0, 0];
        for (name, values) in [("one", &["a", "bc"][..]), ("two", &["true"])] {
            b.push(if layout == 1 { 1 } else { 3 });
            s(&mut b, name);
            let mut head = [0u8; 15];
            (head[0], head[1], head[3]) = (version, 5, values.len() as u8);
            b.extend(head);
            for v in values {
                s(&mut b, v);
                if layout >= 7 {
                    b.extend([5, 0]);
                }
            }
            if layout == 8 {
                b.extend([0; 4]);
            }
            s(&mut b, "v");
            b.push(0);
            b.extend([0xAB; 16]);
            if layout != 1 {
                s(&mut b, "cat");
                b.extend([1, 0, 0, 0]);
            }
        }
        b.push(7);
        b
    }

    /// Parameters of versions not met before are read in the layout that fits.
    #[test]
    fn parameters_of_other_versions() {
        for (version, layout) in [
            (1, 1),
            (5, 5),
            (7, 7),
            (8, 8),
            (9, 8),
            (6, 7),
            (4, 5),
            (2, 1),
        ] {
            let b = list(version, layout);
            let mut r = Reader::new(&b);
            let ps = parameters(&mut r).unwrap_or_else(|e| panic!("{version}: {}", e.reason));
            assert_eq!(r.u8().unwrap(), 7, "{version}: read to its end");
            let got: Vec<_> = (ps.iter())
                .map(|p| (&p.name[..], p.values.join("|"), &p.variable[..], p.verbose))
                .collect();
            let v = layout != 1;
            assert_eq!(
                got,
                [
                    ("one", "a|bc".into(), "v", v),
                    ("two", "true".into(), "v", v)
                ],
                "{version}"
            );
        }
        // Nothing that fits is still refused.
        let mut b = list(9, 8);
        b.truncate(20);
        assert!(parameters(&mut Reader::new(&b)).is_err());
    }
}
