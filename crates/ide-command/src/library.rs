//! Library panel operations, as legacy 5.5 does them.
//!
//! What legacy 5.5 does:
//! - New Symbol: an empty symbol (one layer, one empty keyframe), named "Symbol N" unless
//!   named; its `<Include>` in library order, `itemIcon` 0 for a button, 1 for a graphic.
//! - Duplicate: "<name> copy", then "copy 2", … in the same folder, with a new `itemID`.
//! - Rename: the file, the item and its timeline take the new name, and so does every
//!   instance; the item gets a new `itemID` and `lastModified`.
//! - Delete: the item (a folder with everything in it) and every instance of it.
//! - New Folder: a `DOMFolderItem`, "untitled folder N" unless named. Moving an item into
//!   a folder makes its name (and its instances' `libraryItemName`) "Folder/Name" and its
//!   file `LIBRARY/Folder/Name.xml`; its timeline keeps the short name.
//! - Properties: a new symbol type changes `symbolType` and `itemIcon`; exporting for
//!   ActionScript writes `linkageExportForAS`, `linkageExportInFirstFrame`,
//!   `linkageIdentifier`, `linkageClassName` and drops the `<Include>`'s `loadImmediate`.
//!   Either stamps `lastModified`.
//! - Add to stage: an instance centred on the point (its transformation point at the
//!   centre of the symbol's bounds).

use crate::symbol::{Kind, natural_cmp};
use crate::{Command, Error, FramePath};
use ide_model::node::Wrapped;
use ide_model::style::Fill;
use ide_model::{Document, Include, Item, LibItem, List, PageElement, Timeline, TimelineRef};

const IDENT: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// The commands that make `old` into `new` after a library operation: symbol files and
/// the `<symbols>` list, folders, and the scenes' layers.
pub fn diff(old: &Document, new: &Document) -> Command {
    let mut cmds = Vec::new();
    let mut files = Vec::new();
    for (k, v) in &new.symbols {
        if old.symbols.get(k) != Some(v) {
            files.push((k.clone(), Some(v.clone())));
        }
    }
    for k in old.symbols.keys() {
        if !new.symbols.contains_key(k) {
            files.push((k.clone(), None));
        }
    }
    if !files.is_empty() || old.dom.symbols != new.dom.symbols {
        cmds.push(Command::SetSymbols {
            includes: new.dom.symbols.clone(),
            files,
        });
    }
    if old.dom.folders != new.dom.folders {
        cmds.push(Command::SetFolders(new.dom.folders.clone()));
    }
    if old.dom.fonts != new.dom.fonts {
        cmds.push(Command::SetFonts(new.dom.fonts.clone()));
    }
    if old.dom.media != new.dom.media {
        // The data files of items that are gone go with them.
        let hrefs = |d: &Document| -> Vec<String> {
            d.dom
                .media
                .iter()
                .flat_map(List::iter)
                .filter_map(|m| {
                    m.bitmap_data_href
                        .clone()
                        .or_else(|| m.sound_data_href.clone())
                        .or_else(|| m.video_data_href.clone())
                })
                .collect()
        };
        let kept = hrefs(new);
        cmds.push(Command::SetLibrary {
            media: new.dom.media.clone(),
            files: hrefs(old)
                .into_iter()
                .filter(|h| !kept.contains(h))
                .map(|h| (format!("bin/{h}"), None))
                .collect(),
        });
    }
    let scenes = new.dom.timelines.as_ref().map_or(0, |l| l.items.len());
    for i in 0..scenes {
        let t = TimelineRef::Scene(i);
        let (a, b) = (old.timeline(&t), new.timeline(&t));
        if let (Some(a), Some(b)) = (a, b)
            && a.layers != b.layers
        {
            cmds.push(Command::SetLayers {
                timeline: t,
                layers: b.layers.clone(),
            });
        }
    }
    Command::Batch(cmds)
}

/// Every timeline: the scenes', then the symbols'.
fn timelines_mut(doc: &mut Document) -> Vec<&mut Timeline> {
    let Document { dom, symbols, .. } = doc;
    dom.timelines
        .iter_mut()
        .flat_map(|l| l.iter_mut())
        .chain(
            symbols
                .values_mut()
                .flat_map(|f| f.item.timeline.iter_mut().flat_map(|l| l.iter_mut())),
        )
        .collect()
}

/// Calls `f` on every element list of every timeline (group members too).
pub(crate) fn each_list(doc: &mut Document, f: &mut impl FnMut(&mut List<PageElement>)) {
    fn walk(l: &mut List<PageElement>, f: &mut impl FnMut(&mut List<PageElement>)) {
        f(l);
        for e in l.iter_mut() {
            if let PageElement::Group(g) = e
                && let Some(m) = g.members.as_mut()
            {
                walk(m, f);
            }
        }
    }
    for tl in timelines_mut(doc) {
        for layer in tl.layers.iter_mut().flat_map(|l| l.iter_mut()) {
            for fr in layer.frames.iter_mut().flat_map(|l| l.iter_mut()) {
                if let Some(l) = fr.elements.as_mut() {
                    walk(l, f);
                }
            }
        }
    }
}

/// The path of the symbol file of item `name`.
/// The symbol named `name` (its library path).
pub fn symbol_item<'a>(doc: &'a Document, name: &str) -> Option<&'a ide_model::SymbolItem> {
    doc.symbols.get(&file_of(doc, name)?).map(|s| &s.item)
}

/// The symbol named `name`, to change.
pub(crate) fn symbol_item_mut<'a>(
    doc: &'a mut Document,
    name: &str,
) -> Option<&'a mut ide_model::SymbolItem> {
    let f = file_of(doc, name)?;
    doc.symbols.get_mut(&f).map(|s| &mut s.item)
}

/// The commands that make `old` into `new` (symbol files, the library lists).
pub(crate) fn symbols_diff(old: &Document, new: &Document) -> Command {
    diff(old, new)
}

pub(crate) fn file_of(doc: &Document, name: &str) -> Option<String> {
    doc.symbols
        .iter()
        .find(|(_, f)| f.item.name.as_deref() == Some(name))
        .map(|(k, _)| k.clone())
}

use crate::symbol::{clean_name, has_item, href};

/// The `<Include>` of item `name`, taken out of the list: to be called while its file is still
/// there, as older versions escape file names in another way ([`href`]).
fn take_include(doc: &mut Document, name: &str) -> Option<Include> {
    let file = file_of(doc, name).and_then(|p| Some(p.strip_prefix("LIBRARY/")?.to_owned()));
    let h = file.unwrap_or_else(|| href(name));
    let list = doc.dom.symbols.as_mut()?;
    let at = list
        .items
        .iter()
        .position(|it| matches!(it, Item::Typed(i) if i.href.as_deref() == Some(h.as_str())))?;
    match list.items.remove(at) {
        Item::Typed(i) => Some(i),
        _ => None,
    }
}

/// Whether symbols' files differ by capitals alone (from documents of older versions, with
/// "Link" and "link"): as files in a folder they would be one on Windows and most Macs.
pub fn files_alike(doc: &Document) -> bool {
    let mut seen = std::collections::HashSet::new();
    !doc.symbols.keys().all(|k| seen.insert(k.to_lowercase()))
}

/// Gives each of them a file name of its own ("link (2).xml"); the items keep their names.
pub fn part_files_alike(doc: &mut Document) {
    let mut seen = std::collections::HashSet::new();
    let keys: Vec<String> = doc.symbols.keys().cloned().collect();
    for k in keys {
        if seen.insert(k.to_lowercase()) {
            continue;
        }
        let stem = k.strip_suffix(".xml").unwrap_or(&k);
        let Some(to) = (2..).map(|n| format!("{stem} ({n}).xml")).find(|t| {
            let t = t.to_lowercase();
            !seen.contains(&t) && !doc.symbols.keys().any(|k| k.to_lowercase() == t)
        }) else {
            continue;
        };
        seen.insert(to.to_lowercase());
        let name = |k: &str| k.strip_prefix("LIBRARY/").unwrap_or(k).to_owned();
        let (from, new) = (name(&k), name(&to));
        for i in doc.dom.symbols.iter_mut().flat_map(|l| l.iter_mut()) {
            if i.href.as_deref() == Some(from.as_str()) {
                i.href = Some(new.clone());
            }
        }
        if let Some(f) = doc.symbols.remove(&k) {
            doc.symbols.insert(to, f);
        }
    }
}

/// Puts an `<Include>` back in library order.
fn put_include(doc: &mut Document, inc: Include) {
    let list = doc.dom.symbols.get_or_insert_with(|| List::new("symbols"));
    let key = |h: &str| h.strip_suffix(".xml").unwrap_or(h).to_owned();
    let mine = key(inc.href.as_deref().unwrap_or(""));
    let at = list
        .items
        .iter()
        .position(|it| match it {
            Item::Typed(i) => {
                natural_cmp(&key(i.href.as_deref().unwrap_or("")), &mine)
                    == std::cmp::Ordering::Greater
            }
            _ => false,
        })
        .unwrap_or(list.items.len());
    list.items.insert(at, Item::Typed(inc));
}

fn check_name(doc: &Document, name: &str) -> Result<(), Error> {
    if name.trim().is_empty() || name.ends_with('/') {
        return Err(Error::BadName);
    }
    if crate::symbol::name_taken(doc, name) {
        return Err(Error::NameTaken);
    }
    Ok(())
}

/// An error when full name `name` is in a folder there isn't.
fn in_a_folder(doc: &Document, name: &str) -> Result<(), Error> {
    match name.rsplit_once('/') {
        Some((folder, _)) if !is_folder(doc, folder) => Err(Error::NoFolder),
        _ => Ok(()),
    }
}

/// The folder part of a library name ("Parts/" for "Parts/Box", "" at the top).
fn folder_of(name: &str) -> &str {
    name.rfind('/').map_or("", |i| &name[..=i])
}

/// Renames item `from` to `to` (full names): its file, `<Include>` and every instance.
fn rename_item(doc: &mut Document, from: &str, to: &str) {
    let include = take_include(doc, from);
    if let Some(path) = file_of(doc, from)
        && let Some(mut f) = doc.symbols.remove(&path)
    {
        f.item.name = Some(to.to_owned());
        doc.symbols.insert(format!("LIBRARY/{}", href(to)), f);
    }
    if let Some(mut inc) = include {
        inc.href = Some(href(to));
        put_include(doc, inc);
    }
    each_list(doc, &mut |l| {
        for e in l.iter_mut() {
            if let PageElement::SymbolInstance(s) = e
                && s.library_item_name.as_deref() == Some(from)
            {
                s.library_item_name = Some(to.to_owned());
            }
        }
    });
}

/// Every instance of symbol `from` made an instance of compiled clip `to` (Convert to Compiled
/// Clip: on every frame, in every symbol), as legacy 5.5 does it: symbols' timelines first, then
/// the scenes; each element list walked from its end, each instance taken out and put back on top
/// (so converted instances end up above the rest, in reverse order), numbered from `next` in that
/// order. It keeps its name, matrix, transformation point, colour and filters; on a scene it gets
/// the data-binding block legacy 5.5 gives compiled clip instances (`scene` its scene label).
pub(crate) fn to_compiled_clip_instances(
    doc: &mut Document,
    from: &str,
    to: &str,
    scene: &str,
    next: &mut u64,
) {
    use ide_xfl::xml::{Element, Node};
    let convert =
        |s: &ide_model::element::SymbolInstance, id: u64, on_scene: bool| -> PageElement {
            let mut x = ide_model::XmlNode::to_xml(s);
            x.name = "DOMCompiledClipInstance".into();
            // Graphic and button settings don't apply to a compiled clip.
            x.attrs.retain(|(k, _)| {
                !matches!(
                    k.as_str(),
                    "symbolType"
                        | "loop"
                        | "firstFrame"
                        | "lastFrame"
                        | "trackAsMenu"
                        | "uniqueID"
                        | "selected"
                )
            });
            x.set_attr("libraryItemName", to);
            x.set_attr("uniqueID", id.to_string());
            x.children
                .retain(|c| !matches!(c, Node::Element(c) if c.name == "dataBindingXML"));
            if on_scene {
                let mut db = Element::new("dataBindingXML");
                db.children.push(Node::CData(format!(
                    "<component metaDataFetched='true' schemaUrl='' schemaOperation='' \
                 sceneRootLabel='{scene}' oldCopiedComponentPath='{id}'>\n</component>\n"
                )));
                x.children.push(Node::Element(db));
            }
            <PageElement as ide_model::XmlNode>::from_xml(&x)
        };
    fn walk(
        l: &mut List<PageElement>,
        f: &mut dyn FnMut(&ide_model::element::SymbolInstance) -> Option<PageElement>,
    ) {
        for e in l.iter_mut() {
            if let PageElement::Group(g) = e
                && let Some(m) = g.members.as_mut()
            {
                walk(m, f);
            }
        }
        let mut moved = Vec::new();
        for i in (0..l.items.len()).rev() {
            let made = match &l.items[i] {
                ide_model::Item::Typed(PageElement::SymbolInstance(s)) => f(s),
                _ => None,
            };
            if let Some(e) = made {
                l.items.remove(i);
                moved.push(ide_model::Item::Typed(e));
            }
        }
        l.items.extend(moved);
    }
    let Document { dom, symbols, .. } = doc;
    let lists = |tl: &mut ide_model::Timeline, on_scene: bool, next: &mut u64| {
        for layer in tl.layers.iter_mut().flat_map(|l| l.iter_mut()) {
            for fr in layer.frames.iter_mut().flat_map(|l| l.iter_mut()) {
                if let Some(l) = fr.elements.as_mut() {
                    walk(l, &mut |s| {
                        if s.library_item_name.as_deref() != Some(from) || s.is_compiled_clip() {
                            return None;
                        }
                        *next += 1;
                        Some(convert(s, *next, on_scene))
                    });
                }
            }
        }
    };
    for f in symbols.values_mut() {
        for tl in f.item.timeline.iter_mut().flat_map(|l| l.iter_mut()) {
            lists(tl, false, next);
        }
    }
    for tl in dom.timelines.iter_mut().flat_map(|l| l.iter_mut()) {
        lists(tl, true, next);
    }
}

/// Whether `name` is a bitmap, sound or video item.
fn is_media(doc: &Document, name: &str) -> bool {
    doc.dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .any(|m| m.name.as_deref() == Some(name))
}

/// Every fill, strokes' too, of shapes and primitives.
fn each_fill(doc: &mut Document, f: &mut dyn FnMut(&mut Fill)) {
    each_list(doc, &mut |l| {
        for e in l.iter_mut() {
            let stroke = |s: &mut ide_model::style::Stroke, f: &mut dyn FnMut(&mut Fill)| {
                if let Some(w) = s.fill.as_mut().and_then(|w| w.get_mut()) {
                    f(w);
                }
            };
            match e {
                PageElement::Shape(sh) => {
                    for s in sh.fills.iter_mut().flat_map(|l| l.iter_mut()) {
                        if let Some(x) = s.fill.as_mut() {
                            f(x);
                        }
                    }
                    for s in sh.strokes.iter_mut().flat_map(|l| l.iter_mut()) {
                        if let Some(s) = s.stroke.as_mut() {
                            stroke(s, f);
                        }
                    }
                }
                PageElement::Primitive(p) => {
                    if let Some(x) = p.fill.as_mut().and_then(|w| w.get_mut()) {
                        f(x);
                    }
                    if let Some(s) = p.stroke.as_mut().and_then(|w| w.get_mut()) {
                        stroke(s, f);
                    }
                }
                _ => {}
            }
        }
    });
}

/// Media item `from` renamed `to` (Rename, Move to…), and everything that uses it: bitmap and
/// video instances, bitmap fills of shapes and strokes, frame sounds.
fn rename_media(doc: &mut Document, from: &str, to: &str) {
    for m in doc.dom.media.iter_mut().flat_map(|l| l.iter_mut()) {
        if m.name.as_deref() == Some(from) {
            m.name = Some(to.to_owned());
        }
    }
    let fix = |n: &mut Option<String>| {
        if n.as_deref() == Some(from) {
            *n = Some(to.to_owned());
        }
    };
    each_fill(doc, &mut |f| {
        if let Fill::Bitmap(b) = f
            && b.bitmap_path.as_deref() == Some(from)
        {
            b.bitmap_path = Some(to.to_owned());
        }
    });
    each_list(doc, &mut |l| {
        for e in l.iter_mut() {
            match e {
                PageElement::BitmapInstance(b) => fix(&mut b.library_item_name),
                PageElement::Video(v) => fix(&mut v.library_item_name),
                _ => {}
            }
        }
    });
    for tl in timelines_mut(doc) {
        for layer in tl.layers.iter_mut().flat_map(|l| l.iter_mut()) {
            for fr in layer.frames.iter_mut().flat_map(|l| l.iter_mut()) {
                fix(&mut fr.sound_name);
            }
        }
    }
}

/// Insert ▸ New Symbol: an empty symbol of `kind`, named `name` (else "Symbol N").
/// Returns the command and its name.
pub fn new_symbol(
    doc: &Document,
    name: Option<&str>,
    kind: Kind,
    now: u64,
) -> Result<(Command, String), Error> {
    let name = match name.map(clean_name).filter(|n| !n.is_empty()) {
        Some(n) => n,
        None => crate::symbol::next_name(doc),
    };
    check_name(doc, &name)?;
    in_a_folder(doc, &name)?;
    let id = crate::symbol::item_id(doc, now);
    let leaf = name.rsplit('/').next().unwrap_or(&name).to_owned();
    let mut file = crate::symbol::symbol_file(&name, kind, &id, now, List::new("elements"));
    if let Some(t) = file
        .item
        .timeline
        .as_mut()
        .and_then(|l| l.iter_mut().next())
    {
        t.name = Some(leaf);
    }
    Ok((
        crate::symbol::add_symbol(doc, &name, kind, id, now, file),
        name,
    ))
}

/// The data file legacy 5.5 writes for every video object for ActionScript (the same 101 bytes in
/// every document; 160 × 120 at bytes 29 and 33).
pub const VIDEO_OBJECT_DAT: [u8; 101] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xa0, 0x00, 0x00,
    0x00, 0x78, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00,
    0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x59, 0x40, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xfe, 0xff,
    0x00, 0x00, 0x00, 0x00, 0x00,
];

/// The size of a video object for ActionScript, in pixels.
pub const VIDEO_OBJECT_SIZE: (f64, f64) = (160.0, 120.0);

/// Library ▸ New Video (Video Properties ▸ Video (ActionScript-controlled)) and
/// `library.addNewItem("video")`: a video object for ActionScript named `name` ("Video 1", "Video
/// 2", … without one), as legacy 5.5 writes it. Returns the command and the item's name.
pub fn new_video(doc: &Document, name: Option<&str>, now: u64) -> Result<(Command, String), Error> {
    let name = match name.map(clean_name).filter(|n| !n.is_empty()) {
        Some(n) => n,
        None => (1..)
            .map(|n| format!("Video {n}"))
            .find(|n| !crate::symbol::name_taken(doc, n))
            .unwrap_or_default(),
    };
    check_name(doc, &name)?;
    let mut media = doc.dom.media.clone().unwrap_or_else(|| List::new("media"));
    let href = crate::next_data_href(&media, now);
    media.push(ide_model::LibItem {
        kind: "DOMVideoItem".into(),
        name: Some(name.clone()),
        item_id: Some(crate::symbol::item_id(doc, now)),
        source_last_imported: Some(now),
        video_data_href: Some(href.clone()),
        channels: Some(0),
        is_special: Some(true),
        ..Default::default()
    });
    Ok((
        Command::SetLibrary {
            media: Some(media),
            files: vec![(
                format!("bin/{href}"),
                Some(VIDEO_OBJECT_DAT.to_vec().into()),
            )],
        },
        name,
    ))
}

/// Every instance of video item `name` gets a `w` × `h` pixel frame.
pub(crate) fn resize_video_instances(doc: &mut Document, name: &str, w: f64, h: f64) {
    each_list(doc, &mut |l| {
        for e in l.iter_mut() {
            if let PageElement::Video(v) = e
                && v.library_item_name.as_deref() == Some(name)
            {
                v.frame_right = Some(w * 20.0);
                v.frame_bottom = Some(h * 20.0);
            }
        }
    });
}

/// Video Properties ▸ Type ▸ Video (ActionScript-controlled) on video `name`, as legacy 5.5 does
/// it: the item keeps its name, source, frame rate and sound settings, loses `videoType`, `width`
/// and `height`, and becomes `isSpecial`; its data file is the video object's 101 bytes with the
/// old header's rates, sound and length (bytes 5–28, 37–44) and bytes 49, 50 and 55 cleared; every
/// instance gets the 160 × 120 frame.
pub fn video_to_object(doc: &Document, name: &str) -> Result<Command, Error> {
    let mut new = doc.clone();
    let m = new
        .dom
        .media
        .iter_mut()
        .flat_map(|l| l.iter_mut())
        .find(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(name))
        .ok_or(Error::NoSymbol)?;
    m.video_type = None;
    m.width = None;
    m.height = None;
    m.is_special = Some(true);
    let href = m.video_data_href.clone().ok_or(Error::NoSymbol)?;
    resize_video_instances(&mut new, name, 160.0, 120.0);
    // The video object's file with the old header's frame rate, sound settings and length;
    // three flags it sets are cleared.
    let mut dat = VIDEO_OBJECT_DAT.to_vec();
    if let Some(old) = doc
        .other
        .get(&format!("bin/{href}"))
        .filter(|d| d.len() >= 45)
    {
        dat[5..29].copy_from_slice(&old[5..29]);
        dat[37..45].copy_from_slice(&old[37..45]);
        for i in [49, 50, 55] {
            dat[i] = 0;
        }
    }
    Ok(Command::Batch(vec![
        diff(doc, &new),
        Command::SetLibrary {
            media: new.dom.media.clone(),
            files: vec![(format!("bin/{href}"), Some(dat.into()))],
        },
    ]))
}

/// Duplicate: a copy of symbol `name` named "<name> copy" (then "copy 2", …). Returns the
/// command and the copy's name.
pub fn duplicate(doc: &Document, name: &str, now: u64) -> Result<(Command, String), Error> {
    let new = copy_name(doc, name);
    let c = duplicate_as(doc, name, &new, now)?;
    Ok((c, new))
}

/// The name Duplicate offers for a copy of `name`: "<name> copy", then "<name> copy 2", …
pub fn copy_name(doc: &Document, name: &str) -> String {
    let base = format!("{name} copy");
    if crate::symbol::name_taken(doc, &base) {
        (2..)
            .map(|k| format!("{base} {k}"))
            .find(|n| !crate::symbol::name_taken(doc, n))
            .unwrap_or_default()
    } else {
        base
    }
}

/// A copy of symbol `name` named `new`.
pub fn duplicate_as(doc: &Document, name: &str, new: &str, now: u64) -> Result<Command, Error> {
    let path = file_of(doc, name).ok_or(Error::NoSymbol)?;
    let new = clean_name(new);
    if new.is_empty() {
        return Err(Error::BadName);
    }
    if crate::symbol::name_taken(doc, &new) {
        return Err(Error::NameTaken);
    }
    let mut file = doc.symbols[&path].clone().into_inner();
    let id = crate::symbol::item_id(doc, now);
    file.item.name = Some(new.clone());
    file.item.item_id = Some(id.clone());
    file.item.last_modified = Some(now);
    let leaf = new.rsplit('/').next().unwrap_or(&new).to_owned();
    if let Some(t) = file
        .item
        .timeline
        .as_mut()
        .and_then(|l| l.iter_mut().next())
    {
        t.name = Some(leaf);
    }
    let kind = Kind::of(file.item.symbol_type.as_deref().unwrap_or(""));
    Ok(crate::symbol::add_symbol(doc, &new, kind, id, now, file))
}

/// Rename: item `name` (a symbol, or a folder with everything in it) becomes `leaf` in
/// the same folder. A renamed symbol gets a new `itemID` and `lastModified`.
pub fn rename(doc: &Document, name: &str, leaf: &str, now: u64) -> Result<Command, Error> {
    let leaf = &clean_name(leaf);
    if leaf.is_empty() || leaf.contains('/') {
        return Err(Error::BadName);
    }
    let to = format!("{}{leaf}", folder_of(name));
    if to == name {
        return Ok(Command::Batch(Vec::new()));
    }
    // (Its own name in other capitals is free.)
    if to.to_lowercase() != name.to_lowercase() || has_item(doc, &to) {
        check_name(doc, &to)?;
    }
    let mut new = doc.clone();
    if file_of(doc, name).is_some() {
        let id = crate::symbol::item_id(doc, now);
        rename_item(&mut new, name, &to);
        let p = format!("LIBRARY/{}", href(&to));
        if let Some(f) = new.symbols.get_mut(&p) {
            f.item.item_id = Some(id.clone());
            f.item.last_modified = Some(now);
            if let Some(t) = f.item.timeline.as_mut().and_then(|l| l.iter_mut().next()) {
                t.name = Some(leaf.to_owned());
            }
        }
        if let Some(mut inc) = take_include(&mut new, &to) {
            inc.item_id = Some(id);
            inc.last_modified = Some(now);
            put_include(&mut new, inc);
        }
    } else if is_folder(doc, name) {
        move_folder(&mut new, name, &to);
    } else if is_media(doc, name) {
        rename_media(&mut new, name, &to);
    } else if crate::fonts::find(doc, name).is_some() {
        rename_font(&mut new, name, &to);
    } else {
        return Err(Error::NoSymbol);
    }
    Ok(diff(doc, &new))
}

/// Whether `name` is a library folder.
pub fn is_folder(doc: &Document, name: &str) -> bool {
    doc.dom
        .folders
        .iter()
        .flat_map(List::iter)
        .any(|f| f.name.as_deref() == Some(name))
}

/// Renames folder `from` to `to` with everything in it.
fn move_folder(doc: &mut Document, from: &str, to: &str) {
    let inside = format!("{from}/");
    for f in doc.dom.folders.iter_mut().flat_map(|l| l.iter_mut()) {
        if let Some(n) = f.name.clone() {
            if n == from {
                f.name = Some(to.to_owned());
            } else if let Some(rest) = n.strip_prefix(&inside) {
                f.name = Some(format!("{to}/{rest}"));
            }
        }
    }
    let names: Vec<String> = doc
        .symbols
        .values()
        .filter_map(|f| f.item.name.clone())
        .filter(|n| n.starts_with(&inside))
        .collect();
    for n in names {
        let rest = &n[inside.len()..];
        rename_item(doc, &n, &format!("{to}/{rest}"));
    }
    let names: Vec<String> = [&doc.dom.media, &doc.dom.fonts]
        .into_iter()
        .flatten()
        .flat_map(List::iter)
        .filter_map(|m| m.name.clone())
        .filter(|n| n.starts_with(&inside))
        .collect();
    for n in names {
        let rest = &n[inside.len()..];
        rename_media(doc, &n, &format!("{to}/{rest}"));
        rename_font(doc, &n, &format!("{to}/{rest}"));
    }
}

/// Font item `from` renamed `to`.
fn rename_font(doc: &mut Document, from: &str, to: &str) {
    for f in doc.dom.fonts.iter_mut().flat_map(|l| l.iter_mut()) {
        if f.name.as_deref() == Some(from) {
            f.name = Some(to.to_owned());
        }
    }
}

/// Delete on several items: a folder takes what is in it, selected too or not.
pub fn delete_items(doc: &Document, names: &[String]) -> Result<Command, Error> {
    let mut new = doc.clone();
    let mut done: Vec<&String> = Vec::new();
    for n in outermost(names) {
        if !done.contains(&n) {
            let c = delete(&new, n)?;
            crate::apply(&mut new, &c)?;
            done.push(n);
        }
    }
    Ok(diff(doc, &new))
}

/// Where the element at `path` is once the items `names` (folders with what is in them) and
/// their instances are deleted; `None`: it goes too.
pub fn path_after_delete(
    doc: &Document,
    path: &crate::ElementPath,
    names: &[String],
) -> Option<crate::ElementPath> {
    let gone = |n: &Option<String>| {
        (n.as_deref()).is_some_and(|n| names.iter().any(|g| n == g || holds(g, n)))
    };
    if matches!(&path.timeline, ide_model::TimelineRef::Symbol(n) if gone(&Some(n.clone()))) {
        return None;
    }
    let goes = |it: &Item<PageElement>| match it {
        Item::Typed(PageElement::SymbolInstance(s)) => gone(&s.library_item_name),
        Item::Typed(PageElement::BitmapInstance(b)) => gone(&b.library_item_name),
        Item::Typed(PageElement::Video(v)) => gone(&v.library_item_name),
        _ => false,
    };
    let mut to = path.clone();
    for k in 0..path.element.len() {
        let list = crate::list_ref(
            doc,
            &crate::FramePath {
                timeline: path.timeline.clone(),
                layer: path.layer,
                keyframe: path.keyframe,
                group: path.element[..k].to_vec(),
            },
        )??;
        let i = path.element[k];
        if goes(list.items.get(i)?) {
            return None;
        }
        to.element[k] = i - list.items[..i].iter().filter(|it| goes(it)).count();
    }
    Some(to)
}

/// Delete: item `name` (a folder with everything in it) and every instance of it.
pub fn delete(doc: &Document, name: &str) -> Result<Command, Error> {
    let mut new = doc.clone();
    let mut gone: Vec<String> = Vec::new();
    if is_folder(doc, name) {
        let inside = format!("{name}/");
        if let Some(l) = new.dom.folders.as_mut() {
            l.items.retain(|it| match it {
                Item::Typed(f) => f
                    .name
                    .as_deref()
                    .is_none_or(|n| n != name && !n.starts_with(&inside)),
                _ => true,
            });
        }
        gone.extend(
            doc.symbols
                .values()
                .filter_map(|f| f.item.name.clone())
                .filter(|n| n.starts_with(&inside)),
        );
        gone.extend(
            doc.dom
                .media
                .iter()
                .flat_map(List::iter)
                .filter_map(|m| m.name.clone())
                .filter(|n| n.starts_with(&inside)),
        );
        if let Some(l) = new.dom.fonts.as_mut() {
            l.items.retain(|it| {
                !matches!(it, Item::Typed(f)
                    if f.name.as_deref().is_some_and(|n| n.starts_with(&inside)))
            });
            if l.items.is_empty() {
                new.dom.fonts = None;
            }
        }
    } else if file_of(doc, name).is_some()
        || doc
            .dom
            .media
            .iter()
            .flat_map(List::iter)
            .any(|m| m.name.as_deref() == Some(name))
    {
        // A symbol, or a bitmap, sound or video.
        gone.push(name.to_owned());
    } else if crate::fonts::find(doc, name).is_some() {
        if let Some(l) = new.dom.fonts.as_mut() {
            l.items
                .retain(|it| !matches!(it, Item::Typed(f) if f.name.as_deref() == Some(name)));
            if l.items.is_empty() {
                new.dom.fonts = None;
            }
        }
    } else {
        return Err(Error::NoSymbol);
    }
    for n in &gone {
        take_include(&mut new, n);
        if let Some(p) = file_of(&new, n) {
            new.symbols.remove(&p);
        }
    }
    // Media items (bitmaps, sounds, videos) go from the library's list.
    if let Some(l) = new.dom.media.as_mut() {
        l.items.retain(|it| match it {
            Item::Typed(m) => m
                .name
                .as_deref()
                .is_none_or(|n| !gone.iter().any(|g| g == n)),
            _ => true,
        });
        if l.items.is_empty() {
            new.dom.media = None;
        }
    }
    let used = |n: &Option<String>| n.as_deref().is_none_or(|n| !gone.iter().any(|g| g == n));
    each_list(&mut new, &mut |l| {
        l.items.retain(|it| match it {
            Item::Typed(PageElement::SymbolInstance(s)) => used(&s.library_item_name),
            Item::Typed(PageElement::BitmapInstance(b)) => used(&b.library_item_name),
            Item::Typed(PageElement::Video(v)) => used(&v.library_item_name),
            _ => true,
        });
    });
    // What was filled with a bitmap is red, as in legacy 5.5, and a frame's sound goes with its
    // settings.
    each_fill(&mut new, &mut |f| {
        if matches!(f, Fill::Bitmap(b) if b.bitmap_path.is_some() && !used(&b.bitmap_path)) {
            *f = Fill::Solid(ide_model::style::SolidColor {
                color: Some("#FF0000".into()),
                ..Default::default()
            });
        }
    });
    for tl in timelines_mut(&mut new) {
        for layer in tl.layers.iter_mut().flat_map(|l| l.iter_mut()) {
            for fr in layer.frames.iter_mut().flat_map(|l| l.iter_mut()) {
                if fr.sound_name.is_some() && !used(&fr.sound_name) {
                    crate::sound::FrameSound::apply(None, fr);
                }
            }
        }
    }
    Ok(diff(doc, &new))
}

/// New Folder: named `name` (else "untitled folder N"), at the top of the library.
/// Returns the command and its name.
pub fn new_folder(
    doc: &Document,
    name: Option<&str>,
    now: u64,
) -> Result<(Command, String), Error> {
    let name = match name.map(clean_name).filter(|n| !n.is_empty()) {
        Some(n) => n,
        None => (1..)
            .map(|k| format!("untitled folder {k}"))
            .find(|n| !crate::symbol::name_taken(doc, n))
            .unwrap_or_default(),
    };
    check_name(doc, &name)?;
    in_a_folder(doc, &name)?;
    let mut new = doc.clone();
    let item = LibItem {
        kind: "DOMFolderItem".into(),
        name: Some(name.clone()),
        item_id: Some(crate::symbol::item_id(doc, now)),
        ..Default::default()
    };
    let list = new.dom.folders.get_or_insert_with(|| List::new("folders"));
    let at = list
        .items
        .iter()
        .position(|it| match it {
            Item::Typed(f) => {
                natural_cmp(f.name.as_deref().unwrap_or(""), &name) == std::cmp::Ordering::Greater
            }
            _ => false,
        })
        .unwrap_or(list.items.len());
    list.items.insert(at, Item::Typed(item));
    Ok((diff(doc, &new), name))
}

/// Move to folder: item `name` into `folder` ("" for the top). Its `itemID` and
/// `lastModified` stay.
pub fn move_to_folder(doc: &Document, folder: &str, name: &str) -> Result<Command, Error> {
    if !folder.is_empty() && !is_folder(doc, folder) {
        return Err(Error::NoFolder);
    }
    if holds(name, folder) {
        return Err(Error::IntoItself);
    }
    let leaf = name.rsplit('/').next().unwrap_or(name);
    let to = if folder.is_empty() {
        leaf.to_owned()
    } else {
        format!("{folder}/{leaf}")
    };
    if to == name {
        return Ok(Command::Batch(Vec::new()));
    }
    check_name(doc, &to)?;
    let mut new = doc.clone();
    if is_folder(doc, name) {
        move_folder(&mut new, name, &to);
    } else if file_of(doc, name).is_some() {
        rename_item(&mut new, name, &to);
    } else if is_media(doc, name) {
        rename_media(&mut new, name, &to);
    } else {
        return Err(Error::NoSymbol);
    }
    Ok(diff(doc, &new))
}

/// `names` without what lies in another of them (a folder takes its contents along).
fn outermost(names: &[String]) -> Vec<&String> {
    let inside = |n: &str| {
        names.iter().any(|f| {
            n.strip_prefix(f.as_str())
                .is_some_and(|r| r.starts_with('/'))
        })
    };
    names.iter().filter(|n| !inside(n)).collect()
}

/// Item `name`'s full name in `folder` ("" for the top).
fn name_in(folder: &str, name: &str) -> String {
    let leaf = name.rsplit('/').next().unwrap_or(name);
    if folder.is_empty() {
        leaf.to_owned()
    } else {
        format!("{folder}/{leaf}")
    }
}

/// Whether `folder` is `name` or lies in it: it can't be moved there.
pub fn holds(name: &str, folder: &str) -> bool {
    folder == name || folder.starts_with(&format!("{name}/"))
}

/// Font symbol `f` of another library, whose characters the copied text embeds (found by its
/// face, not its name), where this library's own keep it from coming as it is: a font symbol
/// of the same face and style takes its characters too, one that only shares its name ("Font
/// 1", as every document calls its first) leaves it a free one. Without this the text would
/// be published without its glyphs. False: it can come under its name.
fn carry_font(doc: &Document, fonts: &mut Option<List<LibItem>>, f: &LibItem) -> bool {
    let exported = |f: &LibItem| {
        f.linkage_export_for_as == Some(true) || f.linkage_export_for_rs == Some(true)
    };
    if exported(f) {
        return false;
    }
    let list = fonts.get_or_insert_with(|| List::new("fonts"));
    let style = |f: &LibItem| (f.bold == Some(true), f.italic == Some(true));
    if let Some(mine) = list
        .iter_mut()
        .find(|m| m.font == f.font && style(m) == style(f))
    {
        // One exported without characters of its own has all of them already.
        if exported(mine) && mine.embed_ranges.is_none() && mine.embedded_characters.is_none() {
            return true;
        }
        let mut ranges: Vec<&str> = mine
            .embed_ranges
            .iter()
            .flat_map(|r| r.split('|'))
            .collect();
        for r in f.embed_ranges.iter().flat_map(|r| r.split('|')) {
            if !ranges.contains(&r) {
                ranges.push(r);
            }
        }
        let ranges = ranges.join("|");
        let mut chars = mine.embedded_characters.clone().unwrap_or_default();
        for c in f.embedded_characters.iter().flat_map(|c| c.chars()) {
            if !chars.contains(c) {
                chars.push(c);
            }
        }
        if !ranges.is_empty() {
            mine.embed_ranges = Some(ranges);
        }
        if !chars.is_empty() {
            mine.embedded_characters = Some(chars);
        }
        return true;
    }
    let taken = |n: &str| has_item(doc, n) || list.iter().any(|m| m.name.as_deref() == Some(n));
    if !f.name.as_deref().is_some_and(taken) {
        return false;
    }
    let mut new = f.clone();
    new.name = (1..).map(|k| format!("Font {k}")).find(|n| !taken(n));
    let id = list.iter().filter_map(|m| m.id).max().unwrap_or(0) + 1;
    new.id = Some(id);
    // Item IDs are unique in a library: `time-count`, both in hexadecimal.
    let ids = |i: &str| list.iter().any(|m| m.item_id.as_deref() == Some(i));
    if let Some(old) = f.item_id.as_deref().filter(|i| ids(i)) {
        let time = old.split('-').next().unwrap_or("00000000");
        new.item_id = (id..).map(|k| format!("{time}-{k:08x}")).find(|i| !ids(i));
    }
    list.items.insert(0, Item::Typed(new));
    true
}

/// The items in `folder` and its subfolders (not the folders themselves), the last first.
fn items_in(doc: &Document, folder: &str) -> Vec<String> {
    let symbols = doc.symbols.values().filter_map(|s| s.item.name.clone());
    let others = [&doc.dom.media, &doc.dom.fonts]
        .into_iter()
        .flatten()
        .flat_map(|l| l.iter())
        .filter_map(|m| m.name.clone());
    // Those kept as XML (components, compiled clips).
    let kept = doc
        .dom
        .symbols
        .iter()
        .flat_map(|l| l.iter())
        .filter_map(|i| {
            let bytes = doc
                .other
                .files
                .get(&format!("LIBRARY/{}", i.href.as_deref()?))?;
            let x = ide_xfl::xml::parse(bytes).ok()?;
            x.attr("name").map(str::to_owned)
        });
    let mut out: Vec<String> = symbols
        .chain(others)
        .chain(kept)
        .filter(|n| n != folder && holds(folder, n))
        .collect();
    out.sort();
    out.dedup();
    out.reverse();
    out
}

/// Whether moving items `names` into `folder` meets names already there (legacy 5.5 asks then:
/// Resolve Library Conflict).
pub fn move_clashes(doc: &Document, folder: &str, names: &[String]) -> bool {
    outermost(names).into_iter().any(|n| {
        let to = name_in(folder, n);
        to != *n && !holds(n, folder) && crate::symbol::name_taken(doc, &to)
    })
}

/// Items `names` moved into `folder` ("" for the top) as legacy 5.5 drags them: where the name is
/// taken, with `replace` the moved item takes the other's place and its instances, else it is
/// called "<name> copy". A folder never joins nor replaces another. Items of different kinds, and
/// one that uses the item it would replace, never replace. Returns each item's old and new full
/// name.
pub fn move_items(
    doc: &Document,
    folder: &str,
    names: &[String],
    replace: bool,
) -> Result<(Command, Vec<(String, String)>), Error> {
    if !folder.is_empty() && !is_folder(doc, folder) {
        return Err(Error::NoFolder);
    }
    let mut new = doc.clone();
    let mut moved = Vec::new();
    for n in outermost(names) {
        if !holds(n, folder) {
            let to = move_one(&mut new, n, &name_in(folder, n), replace)?;
            moved.push((n.clone(), to));
        }
    }
    Ok((diff(doc, &new), moved))
}

/// Item `from` to the full name `to`; the name it got.
fn move_one(doc: &mut Document, from: &str, to: &str, replace: bool) -> Result<String, Error> {
    if from == to {
        return Ok(to.to_owned());
    }
    let mut to = to.to_owned();
    if crate::symbol::name_taken(doc, &to) {
        // A folder is never joined to nor replaces another: it becomes "<name> copy", whatever is
        // answered.
        if !(replace && !is_folder(doc, from) && displace(doc, from, &to)) {
            to = copy_name(doc, &to);
        }
    }
    if is_folder(doc, from) {
        move_folder(doc, from, &to);
    } else if file_of(doc, from).is_some() {
        rename_item(doc, from, &to);
    } else if is_media(doc, from) {
        rename_media(doc, from, &to);
    } else if crate::fonts::find(doc, from).is_some() {
        rename_font(doc, from, &to);
    } else {
        return Err(Error::NoSymbol);
    }
    Ok(to)
}

/// Takes item `to` out of the library for `from` to have its name, leaving its instances;
/// `false` when `from` can't replace it.
fn displace(doc: &mut Document, from: &str, to: &str) -> bool {
    let item = |l: &mut Option<List<LibItem>>| {
        if let Some(l) = l {
            l.items
                .retain(|it| !matches!(it, Item::Typed(m) if m.name.as_deref() == Some(to)));
        }
    };
    let media = |n: &str| {
        doc.dom
            .media
            .iter()
            .flat_map(List::iter)
            .find(|m| m.name.as_deref() == Some(n))
            .map(|m| m.kind.clone())
    };
    if file_of(doc, from).is_some()
        && let Some(p) = file_of(doc, to)
    {
        if import_closure(doc, &[from.to_owned()])
            .iter()
            .any(|n| n == to)
        {
            return false;
        }
        doc.symbols.remove(&p);
        take_include(doc, to);
        true
    } else if let Some(k) = media(from)
        && media(to) == Some(k)
    {
        item(&mut doc.dom.media);
        true
    } else if crate::fonts::find(doc, from).is_some() && crate::fonts::find(doc, to).is_some() {
        item(&mut doc.dom.fonts);
        true
    } else {
        false
    }
}

/// Bitmap Properties' settings.
#[derive(Debug, Clone, PartialEq)]
pub struct BitmapProps {
    pub name: String,
    pub smoothing: bool,
    /// Lossless (PNG/GIF), else Photo (JPEG).
    pub lossless: bool,
    /// Photo: Custom quality (`None`: Use publish setting).
    pub quality: Option<u32>,
    /// Photo, Custom: Enable deblocking.
    pub deblocking: bool,
    /// The ActionScript tab.
    pub linkage: ConvertLinkage,
}

/// A bitmap's base class when none is set (Bitmap Properties ▸ ActionScript).
pub const BITMAP_BASE: &str = "flash.display.BitmapData";

impl BitmapProps {
    /// Bitmap `name`'s settings.
    pub fn of(doc: &Document, name: &str) -> Option<Self> {
        let m = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMBitmapItem" && m.name.as_deref() == Some(name))?;
        Some(BitmapProps {
            name: name.rsplit('/').next().unwrap_or(name).to_owned(),
            smoothing: m.allow_smoothing == Some(true),
            lossless: m.compression_type.as_deref() == Some("lossless"),
            quality: (m.use_imported_jpeg_data == Some(false)).then(|| m.quality.unwrap_or(50)),
            deblocking: m.use_deblocking == Some(true),
            linkage: {
                let on = m.linkage_export_for_as == Some(true);
                ConvertLinkage {
                    export_for_as: on,
                    export_in_first_frame: m.linkage_export_in_first_frame != Some(false),
                    identifier: m.linkage_identifier.clone().unwrap_or_default(),
                    class_name: m.linkage_class_name.clone().unwrap_or_default(),
                    // The default isn't saved.
                    base_class: m
                        .linkage_base_class
                        .clone()
                        .or_else(|| (on && !is_as2(doc)).then(|| BITMAP_BASE.to_owned()))
                        .unwrap_or_default(),
                    export_for_rs: m.linkage_export_for_rs == Some(true),
                    import_for_rs: m.linkage_import_for_rs == Some(true),
                    url: m.linkage_url.clone().unwrap_or_default(),
                }
            },
        })
    }
}

/// Bitmap Properties' OK on bitmap `name`, as legacy 5.5 saves it (
/// Photo with Custom quality 100 and smoothing: `allowSmoothing="true"
/// useImportedJPEGData="false" quality="100"`, no `compressionType`): one step, the rename
/// (with what uses it) included.
pub fn set_bitmap_props(
    doc: &Document,
    name: &str,
    p: &BitmapProps,
    now: u64,
) -> Result<Command, Error> {
    let mut new = doc.clone();
    let it = new
        .dom
        .media
        .iter_mut()
        .flat_map(|l| l.iter_mut())
        .find(|m| m.kind == "DOMBitmapItem" && m.name.as_deref() == Some(name))
        .ok_or(Error::NoSymbol)?;
    it.allow_smoothing = p.smoothing.then_some(true);
    it.compression_type = p.lossless.then(|| "lossless".to_owned());
    match p.quality.filter(|_| !p.lossless) {
        Some(q) => {
            it.use_imported_jpeg_data = Some(false);
            it.quality = Some(q.min(100));
        }
        None if !p.lossless => it.use_imported_jpeg_data = None,
        None => {}
    }
    it.use_deblocking = (p.deblocking && p.quality.is_some() && !p.lossless).then_some(true);
    // Linkage as legacy 5.5 saves it (bmp2.fla): `linkageExportForAS`, `linkageClassName`; Export
    // in frame 1 and the BitmapData base class are the defaults, left out.
    let l = &p.linkage;
    let (on, import) = (l.export_for_as, l.import_for_rs && !l.export_for_as);
    let text = |s: &str| ((on || import) && !s.trim().is_empty()).then(|| s.trim().to_owned());
    it.linkage_export_for_as = on.then_some(true);
    it.linkage_export_for_rs = (on && l.export_for_rs).then_some(true);
    it.linkage_import_for_rs = import.then_some(true);
    it.linkage_export_in_first_frame =
        ((on && !l.export_in_first_frame) || import).then_some(false);
    it.linkage_identifier = text(&l.identifier);
    it.linkage_class_name = text(&l.class_name);
    it.linkage_base_class = text(&l.base_class).filter(|b| on && b != BITMAP_BASE);
    it.linkage_url = text(&l.url).filter(|_| import || l.export_for_rs);
    let leaf = p.name.trim();
    let mut cmds = vec![diff(doc, &new)];
    if !leaf.is_empty() && leaf != name.rsplit('/').next().unwrap_or(name) {
        let mut d = doc.clone();
        crate::apply(&mut d, &cmds[0])?;
        cmds.push(rename(&d, name, leaf, now)?);
    }
    Ok(Command::Batch(cmds))
}

/// A symbol's linkage (Symbol Properties ▸ ActionScript Linkage).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Linkage {
    pub export_for_as: bool,
    pub export_in_first_frame: bool,
    pub class_name: String,
    pub base_class: Option<String>,
}

/// Symbol Properties: a new type and/or linkage for symbol `name`.
pub fn set_properties(
    doc: &Document,
    name: &str,
    kind: Option<Kind>,
    linkage: Option<&Linkage>,
    now: u64,
) -> Result<Command, Error> {
    set_properties_and_grid(doc, name, kind, linkage, None, now)
}

/// 9-slice guides (`left top right bottom`, pixels in the symbol's space) as legacy 5.5 saves them:
/// whole twips.
pub type ScaleGrid = [f64; 4];

/// Symbol Properties ▸ Enable guides for 9-slice scaling: the guides legacy 5.5 places, a quarter
/// of the content's width and height in from its edges (`bounds`: `x0 y0 x1 y1` twips, strokes
/// included), the quarter in whole twips rounded down (33.3 px wide content gets guides at 8.3 and
/// 25).
pub fn default_scale_grid(bounds: [f64; 4]) -> ScaleGrid {
    let [x0, y0, x1, y1] = bounds.map(|v| v.round() as i64);
    let (qx, qy) = ((x1 - x0) / 4, (y1 - y0) / 4);
    [x0 + qx, y0 + qy, x1 - qx, y1 - qy].map(|t| t as f64 / 20.0)
}

/// Symbol `name`'s 9-slice guides, if it has them.
pub fn scale_grid(doc: &Document, name: &str) -> Option<ScaleGrid> {
    let path = file_of(doc, name)?;
    let it = &doc.symbols.get(&path)?.item;
    Some([
        it.scale_grid_left?,
        it.scale_grid_top?,
        it.scale_grid_right?,
        it.scale_grid_bottom?,
    ])
}

/// Sets (or with `None` removes) symbol `name`'s 9-slice guides: moving a guide in
/// symbol-editing mode, or the Symbol Properties checkbox.
pub fn set_scale_grid(
    doc: &Document,
    name: &str,
    grid: Option<ScaleGrid>,
    now: u64,
) -> Result<Command, Error> {
    set_properties_and_grid(doc, name, None, None, Some(grid), now)
}

/// Symbol Properties with the 9-slice checkbox: `grid` `Some` sets or removes the guides,
/// `None` leaves them.
pub fn set_properties_and_grid(
    doc: &Document,
    name: &str,
    kind: Option<Kind>,
    linkage: Option<&Linkage>,
    grid: Option<Option<ScaleGrid>>,
    now: u64,
) -> Result<Command, Error> {
    let path = file_of(doc, name).ok_or(Error::NoSymbol)?;
    let mut new = doc.clone();
    let mut inc = take_include(&mut new, name).ok_or(Error::NoSymbol)?;
    let f = new.symbols.get_mut(&path).ok_or(Error::NoSymbol)?;
    if let Some(k) = kind {
        f.item.symbol_type = k.attr().map(str::to_owned);
        inc.item_icon = match k {
            Kind::MovieClip => None,
            Kind::Button => Some("0".into()),
            Kind::Graphic => Some("1".into()),
        };
    }
    if let Some(l) = linkage {
        let it = &mut f.item;
        if l.export_for_as {
            it.linkage_export_for_as = Some(true);
            it.linkage_export_in_first_frame = (!l.export_in_first_frame).then_some(false);
            it.linkage_identifier = Some(l.class_name.clone());
            // No class (an AS2 symbol exported by identifier) leaves none.
            it.linkage_class_name = (!l.class_name.is_empty()).then(|| l.class_name.clone());
            it.linkage_base_class = l.base_class.clone();
            inc.load_immediate = None;
        } else {
            it.linkage_export_for_as = None;
            it.linkage_export_in_first_frame = None;
            it.linkage_identifier = None;
            it.linkage_class_name = None;
            it.linkage_base_class = None;
            inc.load_immediate = Some(false);
        }
    }
    if let Some(g) = grid {
        // In whole twips, as legacy 5.5 keeps them (a guide set to -20.07 reads back -20.05).
        let g = g.map(|g| g.map(|v| (v * 20.0).round() / 20.0));
        let it = &mut f.item;
        it.scale_grid_left = g.map(|g| g[0]);
        it.scale_grid_top = g.map(|g| g[1]);
        it.scale_grid_right = g.map(|g| g[2]);
        it.scale_grid_bottom = g.map(|g| g[3]);
    }
    f.item.last_modified = Some(now);
    inc.last_modified = Some(now);
    put_include(&mut new, inc);
    Ok(diff(doc, &new))
}

/// Convert to Symbol's Advanced section: the new symbol's linkage as that dialog writes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConvertLinkage {
    pub export_for_as: bool,
    pub export_in_first_frame: bool,
    /// ActionScript 2.0's identifier (the dialog greys it in AS3 documents).
    pub identifier: String,
    pub class_name: String,
    /// Not written when empty or the type's default (`flash.display.MovieClip`, …).
    pub base_class: String,
    pub export_for_rs: bool,
    pub import_for_rs: bool,
    pub url: String,
}

impl ConvertLinkage {
    /// Whether the dialog asked for anything.
    pub fn any(&self) -> bool {
        self.export_for_as || self.export_for_rs || self.import_for_rs
    }
}

/// The base class AS3 gives a symbol of `kind` (the dialog fills it in, and leaves it out
/// of the file).
pub fn default_base_class(kind: Kind) -> &'static str {
    match kind {
        Kind::Button => "flash.display.SimpleButton",
        _ => "flash.display.MovieClip",
    }
}

/// Convert to Symbol's Advanced section applied to the symbol it just made, as legacy 5.5 writes
/// it:
/// - Export for ActionScript: `linkageExportForAS`, `linkageExportInFirstFrame="false"` when
///   unticked, the class (AS3; no identifier) or the identifier and any AS 2.0 class (AS2),
///   a base class other than the type's default.
/// - Export for runtime sharing: `linkageExportForRS` and the URL, with the above.
/// - Import for runtime sharing (no export for ActionScript): `linkageImportForRS`,
///   `linkageExportInFirstFrame="false"`, the class and the URL.
/// - 9-slice guides `grid`.
///
/// Any of the linkage drops the `<Include>`'s `loadImmediate="false"`. The attributes go
/// before `lastModified`.
pub fn set_convert_linkage(
    doc: &Document,
    name: &str,
    l: &ConvertLinkage,
    grid: Option<ScaleGrid>,
    now: u64,
) -> Result<Command, Error> {
    let path = file_of(doc, name).ok_or(Error::NoSymbol)?;
    let as2 = is_as2(doc);
    let mut new = doc.clone();
    let mut inc = take_include(&mut new, name).ok_or(Error::NoSymbol)?;
    let it = &mut new.symbols.get_mut(&path).ok_or(Error::NoSymbol)?.item;
    write_linkage(it, l, as2);
    if l.any() {
        inc.load_immediate = None;
    }
    if let Some(g) = grid {
        set_grid(it, Some(g));
    }
    order_linkage(it);
    it.last_modified = Some(now);
    inc.last_modified = Some(now);
    put_include(&mut new, inc);
    Ok(diff(doc, &new))
}

/// Whether `doc` publishes ActionScript 2.0 (or 1.0).
fn is_as2(doc: &Document) -> bool {
    doc.publish_settings
        .as_ref()
        .is_some_and(|x| crate::publish_settings::script(x) < 3)
}

/// The linkage attributes as the Advanced section writes them (see [`set_convert_linkage`]),
/// any old ones cleared first.
fn write_linkage(it: &mut ide_model::SymbolItem, l: &ConvertLinkage, as2: bool) {
    let kind = Kind::of(it.symbol_type.as_deref().unwrap_or(""));
    let text = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
    it.linkage_export_for_as = None;
    it.linkage_export_for_rs = None;
    it.linkage_import_for_rs = None;
    it.linkage_export_in_first_frame = None;
    it.linkage_identifier = None;
    it.linkage_class_name = None;
    it.linkage_base_class = None;
    it.linkage_url = None;
    if l.export_for_as {
        it.linkage_export_for_as = Some(true);
        it.linkage_export_for_rs = l.export_for_rs.then_some(true);
        it.linkage_export_in_first_frame = (!l.export_in_first_frame).then_some(false);
        if as2 {
            it.linkage_identifier = text(&l.identifier);
        }
        it.linkage_class_name = text(&l.class_name);
        it.linkage_base_class =
            text(&l.base_class).filter(|b| !as2 && b != default_base_class(kind));
        it.linkage_url = if l.export_for_rs { text(&l.url) } else { None };
    } else if l.import_for_rs {
        it.linkage_import_for_rs = Some(true);
        it.linkage_export_in_first_frame = Some(false);
        if as2 {
            it.linkage_identifier = text(&l.identifier);
        }
        it.linkage_class_name = text(&l.class_name);
        it.linkage_url = text(&l.url);
    }
}

/// 9-slice guides in whole twips, as legacy 5.5 keeps them (`None` removes them).
fn set_grid(it: &mut ide_model::SymbolItem, g: Option<ScaleGrid>) {
    let g = g.map(|g| g.map(|v| (v * 20.0).round() / 20.0));
    it.scale_grid_left = g.map(|g| g[0]);
    it.scale_grid_top = g.map(|g| g[1]);
    it.scale_grid_right = g.map(|g| g[2]);
    it.scale_grid_bottom = g.map(|g| g[3]);
}

/// Where legacy 5.5 writes linkage and guide attributes it adds: before `lastModified`.
fn order_linkage(it: &mut ide_model::SymbolItem) {
    if !it.meta.orders("lastModified") {
        it.meta.place_before(&["name", "itemID", "symbolType"], "");
    }
    it.meta.place_before(
        &[
            "linkageExportForAS",
            "linkageExportForRS",
            "linkageImportForRS",
            "linkageExportInFirstFrame",
            "linkageIdentifier",
            "linkageClassName",
            "linkageBaseClass",
            "linkageURL",
            "scaleGridLeft",
            "scaleGridRight",
            "scaleGridTop",
            "scaleGridBottom",
        ],
        "lastModified",
    );
    it.meta.place_before(&["lastModified"], "");
}

/// Symbol Properties' OK: the type, the whole Advanced section's linkage (as Convert to Symbol
/// writes it; none drops the `<Include>`'s loading) and, with `grid` `Some`, the 9-slice guides set
/// or removed.
pub fn set_symbol_properties(
    doc: &Document,
    name: &str,
    kind: Kind,
    l: &ConvertLinkage,
    grid: Option<Option<ScaleGrid>>,
    now: u64,
) -> Result<Command, Error> {
    let path = file_of(doc, name).ok_or(Error::NoSymbol)?;
    let as2 = is_as2(doc);
    let mut new = doc.clone();
    let mut inc = take_include(&mut new, name).ok_or(Error::NoSymbol)?;
    let it = &mut new.symbols.get_mut(&path).ok_or(Error::NoSymbol)?.item;
    it.symbol_type = kind.attr().map(str::to_owned);
    inc.item_icon = match kind {
        Kind::MovieClip => None,
        Kind::Button => Some("0".into()),
        Kind::Graphic => Some("1".into()),
    };
    write_linkage(it, l, as2);
    inc.load_immediate = (!l.any()).then_some(false);
    if let Some(g) = grid {
        set_grid(it, g);
    }
    order_linkage(it);
    it.last_modified = Some(now);
    inc.last_modified = Some(now);
    put_include(&mut new, inc);
    Ok(diff(doc, &new))
}

/// Symbol `name`'s linkage as the Advanced section shows it.
pub fn symbol_linkage(doc: &Document, name: &str) -> Option<ConvertLinkage> {
    let it = &doc.symbols.get(&file_of(doc, name)?)?.item;
    Some(ConvertLinkage {
        export_for_as: it.linkage_export_for_as == Some(true),
        export_in_first_frame: it.linkage_export_in_first_frame != Some(false),
        identifier: it.linkage_identifier.clone().unwrap_or_default(),
        class_name: it.linkage_class_name.clone().unwrap_or_default(),
        base_class: it.linkage_base_class.clone().unwrap_or_default(),
        export_for_rs: it.linkage_export_for_rs == Some(true),
        import_for_rs: it.linkage_import_for_rs == Some(true),
        url: it.linkage_url.clone().unwrap_or_default(),
    })
}

/// A compiled clip's Properties: legacy 5.5's Symbol Properties with only the linkage, the
/// identifier and class shown but not editable.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClipLinkage {
    pub export_for_as: bool,
    pub export_in_first_frame: bool,
    pub export_for_rs: bool,
    pub import_for_rs: bool,
    pub url: String,
}

/// Compiled clip `name`'s linkage as its Properties shows it.
pub fn clip_linkage(doc: &Document, name: &str) -> Option<ClipLinkage> {
    let m = doc
        .dom
        .media
        .iter()
        .flat_map(List::iter)
        .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))?;
    Some(ClipLinkage {
        export_for_as: m.linkage_export_for_as == Some(true),
        export_in_first_frame: m.linkage_export_in_first_frame != Some(false),
        export_for_rs: m.linkage_export_for_rs == Some(true),
        import_for_rs: m.linkage_import_for_rs == Some(true),
        url: m.linkage_url.clone().unwrap_or_default(),
    })
}

/// Whether an item other than `name` exports or imports identifier `id` (ActionScript 2.0's
/// identifier, else the class).
pub fn identifier_taken(doc: &Document, name: &str, id: &str) -> bool {
    let linked = |a: Option<bool>, i: Option<bool>| a == Some(true) || i == Some(true);
    let same = |ident: &Option<String>, class: &Option<String>| {
        ident.as_deref().or(class.as_deref()) == Some(id)
    };
    doc.dom.media.iter().flat_map(List::iter).any(|m| {
        m.name.as_deref() != Some(name)
            && linked(m.linkage_export_for_as, m.linkage_import_for_rs)
            && same(&m.linkage_identifier, &m.linkage_class_name)
    }) || doc.symbols.values().any(|f| {
        let it = &f.item;
        it.name.as_deref() != Some(name)
            && linked(it.linkage_export_for_as, it.linkage_import_for_rs)
            && same(&it.linkage_identifier, &it.linkage_class_name)
    })
}

/// A compiled clip's Properties: its export and sharing settings (its identifier and class stay).
/// Exporting or importing needs an identifier no other item uses ([`Error::IdentifierTaken`],
/// legacy 5.5's message).
pub fn set_clip_linkage(doc: &Document, name: &str, l: &ClipLinkage) -> Result<Command, Error> {
    let mut new = doc.clone();
    let m = new
        .dom
        .media
        .iter_mut()
        .flat_map(|l| l.iter_mut())
        .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))
        .ok_or(Error::NoSymbol)?;
    let import = l.import_for_rs && !l.export_for_as;
    if (l.export_for_as || import)
        && let Some(id) = m
            .linkage_identifier
            .clone()
            .or(m.linkage_class_name.clone())
        && identifier_taken(doc, name, &id)
    {
        return Err(Error::IdentifierTaken);
    }
    m.linkage_export_for_as = l.export_for_as.then_some(true);
    m.linkage_export_in_first_frame = (!l.export_in_first_frame || import).then_some(false);
    m.linkage_export_for_rs = (l.export_for_as && l.export_for_rs).then_some(true);
    m.linkage_import_for_rs = import.then_some(true);
    let shared = m.linkage_export_for_rs.is_some() || import;
    m.linkage_url = (shared && !l.url.trim().is_empty()).then(|| l.url.trim().to_owned());
    // New attributes go with the linkage, in the type's order.
    let after = [
        "linkageExportInFirstFrame",
        "linkageIdentifier",
        "linkageClassName",
        "linkageBaseClass",
    ];
    let next = |m: &LibItem| {
        m.meta
            .attr_names()
            .into_iter()
            .find(|a| !a.starts_with("linkage") && *a != "name" && *a != "itemID")
            .unwrap_or_default()
    };
    let before = after
        .iter()
        .find(|a| m.meta.orders(a))
        .map(|a| (*a).to_owned())
        .unwrap_or_else(|| next(m));
    m.meta
        .place_before(&["linkageExportForRS", "linkageImportForRS"], &before);
    let tail = next(m);
    m.meta.place_before(&["linkageURL"], &tail);
    Ok(diff(doc, &new))
}

/// Whether symbol `name` is exported for ActionScript.
pub fn is_exported(doc: &Document, name: &str) -> bool {
    file_of(doc, name)
        .and_then(|p| doc.symbols.get(&p))
        .is_some_and(|f| f.item.linkage_export_for_as == Some(true))
}

/// A symbol's source (Symbol Properties ▸ Source), as a script sets it.
#[derive(Debug, Clone, PartialEq)]
pub enum SourceField {
    /// `sourceFilePath`: the source document, a platform path.
    Path(String),
    /// `sourceLibraryName`: the symbol in the source document, with its `itemID` and
    /// `lastModified` there.
    LibraryName {
        name: String,
        item_id: String,
        last_modified: Option<u64>,
    },
    /// `sourceAutoUpdate`: "Always update before publishing".
    AutoUpdate(bool),
}

/// Sets a symbol's source as legacy 5.5 does when a script assigns it. The path comes first: until
/// a symbol has one, the library name and auto-update can't be set ([`Error::NoSource`]; legacy 5.5
/// stops the script). The path alone gives `sourceItemID="00000000-ffffffff"`; the library name the
/// source symbol's item ID and `sourceLastModified`, and its `<Include>` loses
/// `loadImmediate="false"`.
/// The symbol's content stays as it is. The attributes go before `lastModified`, `sourceItemID`
/// last, where legacy 5.5 writes them.
pub fn set_source(
    doc: &Document,
    name: &str,
    field: &SourceField,
    now: u64,
) -> Result<Command, Error> {
    let path = file_of(doc, name).ok_or(Error::NoSymbol)?;
    let mut new = doc.clone();
    let it = &mut new.symbols.get_mut(&path).ok_or(Error::NoSymbol)?.item;
    if !matches!(field, SourceField::Path(_)) && it.source_fla_filepath.is_none() {
        return Err(Error::NoSource);
    }
    // A symbol made here has no source order yet: the order SplashCraft writes it in.
    if !it.meta.orders("lastModified") {
        it.meta
            .place_before(&["name", "itemID", "symbolType", "lastModified"], "");
    }
    match field {
        SourceField::Path(p) => {
            it.source_fla_filepath = Some(p.clone());
            if it.source_item_id.is_none() {
                it.source_item_id = Some("00000000-ffffffff".into());
            }
        }
        SourceField::LibraryName {
            name,
            item_id,
            last_modified,
        } => {
            it.source_library_item_href = Some(name.clone());
            it.source_item_id = Some(item_id.clone());
            it.source_last_modified = *last_modified;
        }
        SourceField::AutoUpdate(on) => it.source_auto_update = on.then_some(true),
    }
    it.last_modified = Some(now);
    it.meta.place_before(
        &[
            "sourceFlashFilepath",
            "sourceLibraryItemHRef",
            "sourceLastModified",
            "sourceAutoUpdate",
        ],
        "lastModified",
    );
    it.meta.place_before(&["sourceItemID"], "");
    // Linked to a source symbol, it loads with the document (no `loadImmediate="false"`).
    let mut inc = take_include(&mut new, name).ok_or(Error::NoSymbol)?;
    if matches!(field, SourceField::LibraryName { .. }) {
        inc.load_immediate = None;
    }
    inc.last_modified = Some(now);
    put_include(&mut new, inc);
    Ok(diff(doc, &new))
}

/// The identifier, class and base class an item had when a script stopped exporting or importing
/// it: legacy 5.5 shows them again when it is exported once more (j1 to j6).
#[derive(Clone, Debug, Default)]
pub struct KeptLinkage([Option<String>; 3]);

/// A linkage property (`linkageExportForAS`, …) of library item `name`, a symbol, bitmap, sound,
/// font, video or compiled clip, set by a script (`item.linkageClassName = …`, `setItemProperty`),
/// as legacy 5.5 does it. Exported or imported, it takes its name as identifier and (ActionScript
/// 3.0) class, and isn't in the first frame. `kept`: what it had before.
pub fn set_script_linkage(
    doc: &Document,
    name: &str,
    prop: &str,
    value: &str,
    kept: &mut Option<KeptLinkage>,
    now: u64,
) -> Result<Command, Error> {
    let as3 = doc
        .publish_settings
        .as_ref()
        .is_none_or(|x| crate::publish_settings::script(x) >= 3);
    let leaf = name.rsplit('/').next().unwrap_or(name);
    let on = value == "true";
    let text = || (!value.is_empty()).then(|| value.to_owned());
    let mut new = doc.clone();
    // Symbols and other items have the same fields.
    macro_rules! set {
        ($it:expr) => {{
            let it = $it;
            let shared = [
                it.linkage_export_for_as,
                it.linkage_export_for_rs,
                it.linkage_import_for_rs,
            ]
            .contains(&Some(true));
            let mut name_it = |it: &mut _| {
                if !shared {
                    let KeptLinkage(k) = kept.take().unwrap_or_else(|| {
                        KeptLinkage([Some(leaf.into()), as3.then(|| leaf.into()), None])
                    });
                    let [id, class, base] = k;
                    let it: &mut _ = it;
                    fields(it, id, class, base);
                }
            };
            match prop {
                "linkageExportForAS" | "linkageExportForRS" | "linkageImportForRS" => {
                    let import = prop == "linkageImportForRS";
                    let flag = match prop {
                        "linkageExportForAS" => &mut it.linkage_export_for_as,
                        "linkageExportForRS" => &mut it.linkage_export_for_rs,
                        _ => &mut it.linkage_import_for_rs,
                    };
                    if (*flag == Some(true)) == on {
                        return Ok(diff(doc, doc));
                    }
                    *flag = on.then_some(true);
                    if on {
                        name_it(&mut *it);
                        // Exporting and importing rule each other out.
                        let other = it.linkage_import_for_rs == Some(true);
                        if import {
                            it.linkage_export_for_as = None;
                            it.linkage_export_for_rs = None;
                        } else {
                            it.linkage_import_for_rs = None;
                        }
                        if !shared || other {
                            it.linkage_export_in_first_frame = Some(false);
                            it.linkage_url = None;
                        }
                    } else {
                        if it.linkage_export_for_rs.is_none() {
                            it.linkage_url = None;
                        }
                        if it.linkage_export_for_as.is_none() && it.linkage_export_for_rs.is_none()
                        {
                            *kept = Some(KeptLinkage([
                                it.linkage_identifier.take(),
                                it.linkage_class_name.take(),
                                it.linkage_base_class.take(),
                            ]));
                            it.linkage_export_in_first_frame = None;
                        }
                    }
                }
                "linkageURL" => it.linkage_url = text(),
                // (legacy 5.5 stops the script: SplashCraft exports it.)
                "linkageClassName" => {
                    if !shared {
                        name_it(&mut *it);
                        it.linkage_export_for_as = Some(true);
                        it.linkage_export_in_first_frame = Some(false);
                    }
                    it.linkage_class_name = text();
                }
                _ if !shared => return Ok(diff(doc, doc)),
                "linkageIdentifier" => {
                    it.linkage_identifier = text();
                    // AS3 keeps them one name; in AS2 the identifier and the class are separate
                    // (Box's identifier set, no class).
                    if as3 {
                        it.linkage_class_name = text();
                    }
                }
                "linkageBaseClass" => it.linkage_base_class = text(),
                "linkageExportInFirstFrame" => {
                    it.linkage_export_in_first_frame = (!on).then_some(false);
                }
                _ => return Err(Error::Unsupported),
            }
            it.linkage_export_for_as == Some(true)
        }};
    }
    if let Some(path) = file_of(doc, name) {
        let mut inc = take_include(&mut new, name).ok_or(Error::NoSymbol)?;
        let f = new.symbols.get_mut(&path).ok_or(Error::NoSymbol)?;
        f.item.last_modified = Some(now);
        fn fields(
            i: &mut ide_model::library::SymbolItem,
            id: Option<String>,
            c: Option<String>,
            b: Option<String>,
        ) {
            (
                i.linkage_identifier,
                i.linkage_class_name,
                i.linkage_base_class,
            ) = (id, c, b);
        }
        let exported = set!(&mut f.item);
        inc.last_modified = Some(now);
        if prop == "linkageExportForAS" || exported {
            inc.load_immediate = (!exported).then_some(false);
        }
        put_include(&mut new, inc);
    } else {
        fn fields(i: &mut LibItem, id: Option<String>, c: Option<String>, b: Option<String>) {
            (
                i.linkage_identifier,
                i.linkage_class_name,
                i.linkage_base_class,
            ) = (id, c, b);
        }
        let item = (new.dom.media.iter_mut())
            .chain(new.dom.fonts.iter_mut())
            .flat_map(|l| l.iter_mut())
            .find(|m| m.name.as_deref() == Some(name))
            .ok_or(Error::NoSymbol)?;
        let _ = set!(item);
    }
    Ok(diff(doc, &new))
}

/// Drags symbol `name` from the Library onto keyframe `frame`: an instance on top,
/// centred on `at` (pixels). Returns the command and the new element's index.
pub fn add_to_stage(
    doc: &Document,
    frame: &FramePath,
    name: &str,
    at: (f64, f64),
) -> Result<(Command, usize), Error> {
    let (mut cmd, i) = place_on(doc, frame, name, at)?;
    // A motion tween keeps to one object: the new one takes its target's place.
    if crate::motion::no_drawing(doc, frame).is_some()
        && let Command::SetElements {
            elements: Some(list),
            ..
        } = &mut cmd
        && i < list.items.len()
    {
        list.items = vec![list.items.swap_remove(i)];
        return Ok((cmd, 0));
    }
    Ok((cmd, i))
}

fn place_on(
    doc: &Document,
    frame: &FramePath,
    name: &str,
    at: (f64, f64),
) -> Result<(Command, usize), Error> {
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    // A bitmap: centred on the point, no transformation point.
    if let Some(m) = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMBitmapItem" && m.name.as_deref() == Some(name))
    {
        let w = (m.frame_right.unwrap_or(0.0) - m.frame_left.unwrap_or(0.0)) / 20.0;
        let h = (m.frame_bottom.unwrap_or(0.0) - m.frame_top.unwrap_or(0.0)) / 20.0;
        let mut inst = ide_model::element::BitmapInstance {
            library_item_name: Some(name.to_owned()),
            ..Default::default()
        };
        crate::set_matrix(
            &mut inst.matrix,
            [1.0, 0.0, 0.0, 1.0, tw(at.0 - w / 2.0), tw(at.1 - h / 2.0)],
        );
        let mut list = crate::frame_ref(doc, frame)
            .ok_or(Error::NoElement)?
            .elements
            .clone()
            .unwrap_or_else(|| List::new("elements"));
        list.items
            .push(Item::Typed(PageElement::BitmapInstance(inst)));
        let i = list.items.len() - 1;
        return Ok((
            Command::SetElements {
                frame: frame.clone(),
                elements: Some(list),
            },
            i,
        ));
    }
    // A video: centred on the point too, its box 160 × 120.
    if doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .any(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(name))
    {
        let (w, h) = VIDEO_OBJECT_SIZE;
        let mut inst = ide_model::VideoInstance {
            library_item_name: Some(name.to_owned()),
            frame_right: Some(w * 20.0),
            frame_bottom: Some(h * 20.0),
            ..Default::default()
        };
        crate::set_matrix(
            &mut inst.matrix,
            [1.0, 0.0, 0.0, 1.0, tw(at.0 - w / 2.0), tw(at.1 - h / 2.0)],
        );
        let mut list = crate::frame_ref(doc, frame)
            .ok_or(Error::NoElement)?
            .elements
            .clone()
            .unwrap_or_else(|| List::new("elements"));
        list.items.push(Item::Typed(PageElement::Video(inst)));
        let i = list.items.len() - 1;
        return Ok((
            Command::SetElements {
                frame: frame.clone(),
                elements: Some(list),
            },
            i,
        ));
    }
    let path = file_of(doc, name).ok_or(Error::NoSymbol)?;
    let kind = Kind::of(doc.symbols[&path].item.symbol_type.as_deref().unwrap_or(""));
    let mut inst = ide_model::element::SymbolInstance {
        library_item_name: Some(name.to_owned()),
        symbol_type: kind.attr().map(str::to_owned),
        loop_mode: (kind == Kind::Graphic).then(|| "loop".to_owned()),
        ..Default::default()
    };
    let ident = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let b =
        crate::symbol::element_bounds(doc, &PageElement::SymbolInstance(inst.clone()), ident, 0)
            .unwrap_or((0.0, 0.0, 0.0, 0.0));
    let (cx, cy) = (tw((b.0 + b.2) / 2.0), tw((b.1 + b.3) / 2.0));
    let nz = |v: f64| (v != 0.0).then_some(v);
    inst.transformation_point = Some(Wrapped::new(
        "transformationPoint",
        ide_model::geom::Point {
            x: nz(cx),
            y: nz(cy),
            ..Default::default()
        },
    ));
    crate::set_matrix(
        &mut inst.matrix,
        [1.0, 0.0, 0.0, 1.0, tw(at.0 - cx), tw(at.1 - cy)],
    );
    let mut list = crate::frame_ref(doc, frame)
        .ok_or(Error::NoElement)?
        .elements
        .clone()
        .unwrap_or_else(|| List::new("elements"));
    list.items
        .push(Item::Typed(PageElement::SymbolInstance(inst)));
    let i = list.items.len() - 1;
    Ok((
        Command::SetElements {
            frame: frame.clone(),
            elements: Some(list),
        },
        i,
    ))
}

/// What an element uses from the library: symbols, bitmaps (placed or as fills), videos
/// (and fonts by face).
fn uses(
    e: &PageElement,
    symbols: &mut Vec<String>,
    media: &mut Vec<String>,
    faces: &mut Vec<String>,
) {
    let fills = |fills: &Option<List<ide_model::style::FillStyle>>, media: &mut Vec<String>| {
        for f in fills.iter().flat_map(List::iter) {
            if let Some(ide_model::style::Fill::Bitmap(b)) = &f.fill {
                media.extend(b.bitmap_path.clone());
            }
        }
    };
    match e {
        PageElement::SymbolInstance(i) => symbols.extend(i.library_item_name.clone()),
        PageElement::BitmapInstance(b) => media.extend(b.library_item_name.clone()),
        PageElement::Video(v) => media.extend(v.library_item_name.clone()),
        PageElement::Shape(sh) => fills(&sh.fills, media),
        PageElement::Group(g) => {
            for m in g.members.iter().flat_map(|l| l.iter()) {
                uses(m, symbols, media, faces);
            }
        }
        PageElement::Text(t) => {
            // By run, not by character: an empty field, filled in while the movie plays, has
            // a face too.
            for r in t.text_runs.iter().flat_map(List::iter) {
                faces.extend(
                    (r.text_attrs.as_ref())
                        .and_then(|w| w.get())
                        .and_then(|a| a.face.clone()),
                );
            }
        }
        _ => {}
    }
}

/// A timeline's uses (its elements' and its frames' sounds).
fn timeline_uses(
    t: &Timeline,
    symbols: &mut Vec<String>,
    media: &mut Vec<String>,
    faces: &mut Vec<String>,
) {
    for l in t.layers.iter().flat_map(|l| l.iter()) {
        for f in l.frames.iter().flat_map(|f| f.iter()) {
            media.extend(f.sound_name.clone());
            for it in f.elements.iter().flat_map(|e| e.items.iter()) {
                match it {
                    Item::Typed(e) => uses(e, symbols, media, faces),
                    // An element kept as XML (a compiled clip's instance): what it names.
                    Item::Other(ide_xfl::xml::Node::Element(x)) => {
                        x.walk(&mut |e: &ide_xfl::xml::Element| {
                            if let Some(n) = e.attr("libraryItemName") {
                                symbols.push(n.to_owned());
                            }
                        });
                    }
                    Item::Other(_) => {}
                }
            }
        }
    }
}

/// The library items `elements` use directly (symbols, bitmaps, videos), for a paste into
/// another document ([`import`] brings what those use in turn).
pub fn elements_use(elements: &[PageElement]) -> Vec<String> {
    let (mut syms, mut meds, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    for e in elements {
        uses(e, &mut syms, &mut meds, &mut faces);
    }
    syms.extend(meds);
    syms.dedup();
    syms
}

/// The library items `frames` use directly: their elements' and their sounds (Paste Frames and
/// Paste Layers in another document).
pub fn frames_use<'a>(frames: impl IntoIterator<Item = &'a ide_model::Frame>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in frames {
        let els: Vec<PageElement> = f.elements.iter().flat_map(|l| l.iter()).cloned().collect();
        for n in elements_use(&els).into_iter().chain(f.sound_name.clone()) {
            if !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// [`rename_uses`] on frames.
pub fn rename_frames_uses<'a>(
    frames: impl IntoIterator<Item = &'a mut ide_model::Frame>,
    map: &[(String, String)],
) {
    for f in frames {
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            rename_uses(std::slice::from_mut(e), map);
        }
        if let Some((_, to)) = map.iter().find(|(a, _)| Some(a) == f.sound_name.as_ref()) {
            f.sound_name = Some(to.clone());
        }
    }
}

/// What brings `names` from `src` into `doc` for a paste, conflicts resolved `how`, and
/// how they are called there where that differs. `None` when `doc` has them all.
#[allow(clippy::type_complexity)]
pub fn bring(
    doc: &Document,
    src: &Document,
    names: &[String],
    how: Conflict,
) -> Option<(Command, Vec<(String, String)>)> {
    if names.is_empty() {
        return None;
    }
    let (c, done, placed) = import_resolved(doc, src, names, how).ok()?;
    if done.is_empty() {
        return None;
    }
    let map = names.iter().cloned().zip(placed).filter(|(a, b)| a != b);
    Some((c, map.collect()))
}

/// The library items `elements` use renamed by `map` (from, to): instances, bitmaps placed or
/// as fills, videos, in groups too (a paste whose items went into "Duplicate Items Folder").
pub fn rename_uses(elements: &mut [PageElement], map: &[(String, String)]) {
    let fix = |n: &mut Option<String>| {
        if let Some((_, to)) = map.iter().find(|(a, _)| Some(a) == n.as_ref()) {
            *n = Some(to.clone());
        }
    };
    for e in elements {
        match e {
            PageElement::SymbolInstance(i) => fix(&mut i.library_item_name),
            PageElement::BitmapInstance(b) => fix(&mut b.library_item_name),
            PageElement::Video(v) => fix(&mut v.library_item_name),
            PageElement::Shape(sh) => {
                for f in sh.fills.iter_mut().flat_map(|l| l.iter_mut()) {
                    if let Some(ide_model::style::Fill::Bitmap(b)) = f.fill.as_mut() {
                        fix(&mut b.bitmap_path);
                    }
                }
            }
            PageElement::Group(g) => {
                if let Some(l) = g.members.as_mut() {
                    for it in l.items.iter_mut() {
                        if let Item::Typed(m) = it {
                            rename_uses(std::slice::from_mut(m), map);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// The Library panel's Use Count: how many times each item is placed, over every timeline
/// (the scenes' and the symbols'): instances, bitmaps, videos and sounds on frames, once per
/// keyframe. Items placed nowhere are left out (0). A movie clip
/// with three instances on the stage counts 3.
pub fn use_counts(doc: &Document) -> std::collections::HashMap<String, usize> {
    let (mut syms, mut meds, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    for t in doc.scenes() {
        timeline_uses(t, &mut syms, &mut meds, &mut faces);
    }
    for f in doc.symbols.values() {
        if let Some(t) = f.item.timeline() {
            timeline_uses(t, &mut syms, &mut meds, &mut faces);
        }
    }
    let mut out = std::collections::HashMap::new();
    for n in syms.into_iter().chain(meds) {
        *out.entry(n).or_insert(0) += 1;
    }
    out
}

/// Library ▸ Select Unused Items: the items nothing in the document's scenes uses, through the
/// symbols they hold (instances, bitmaps placed or as fills, sounds on frames, videos, font symbols
/// by their text's faces), in library order. Folders aren't items. As in legacy 5.5, an item
/// exported for ActionScript but placed nowhere counts as unused.
pub fn unused_items(doc: &Document) -> Vec<String> {
    let (mut syms, mut meds, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    for t in doc.scenes() {
        timeline_uses(t, &mut syms, &mut meds, &mut faces);
    }
    let mut seen: Vec<String> = Vec::new();
    while let Some(n) = syms.pop() {
        if seen.contains(&n) {
            continue;
        }
        if let Some(t) = file_of(doc, &n).and_then(|p| doc.symbols[&p].item.timeline()) {
            timeline_uses(t, &mut syms, &mut meds, &mut faces);
        }
        seen.push(n);
    }
    let mut out: Vec<String> = doc
        .symbols
        .values()
        .filter_map(|f| f.item.name.clone())
        .filter(|n| !seen.contains(n))
        .collect();
    out.extend(
        doc.dom
            .media
            .iter()
            .flat_map(List::iter)
            .filter_map(|m| m.name.clone())
            .filter(|n| !meds.contains(n)),
    );
    out.extend(
        doc.dom
            .fonts
            .iter()
            .flat_map(List::iter)
            .filter_map(|m| m.name.clone())
            .filter(|n| {
                !faces
                    .iter()
                    .any(|f| f == n || f.strip_suffix('*') == Some(n))
            }),
    );
    out.sort_by_key(|n| n.to_lowercase());
    out
}

/// Copies library items `names` of `src` (an external library, a common library, a component's
/// document) into `doc` with everything they use: symbols they hold, bitmaps and sounds (and their
/// data), font symbols their text uses, and the folders they are in. A folder brings everything in
/// it. An item `doc` already has keeps its own (legacy 5.5's Resolve Library Conflict default:
/// don't replace) and isn't followed. Returns the command and the names copied.
pub fn import(
    doc: &Document,
    src: &Document,
    names: &[String],
) -> Result<(Command, Vec<String>), Error> {
    let mut new = doc.clone();
    let mut todo: Vec<String> = names.to_vec();
    let mut done: Vec<String> = Vec::new();
    let mut media_files: Vec<(String, Option<ide_model::Shared<Vec<u8>>>)> = Vec::new();
    let mut media = doc.dom.media.clone();
    let mut fonts = doc.dom.fonts.clone();
    let mut faces = Vec::new();
    let mut swcs: Vec<String> = Vec::new();
    let mut media_files_extra: Vec<(String, Option<ide_model::Shared<Vec<u8>>>)> = Vec::new();
    let has = |d: &Document, m: &Option<List<LibItem>>, f: &Option<List<LibItem>>, n: &str| {
        has_item(d, n)
            || m.iter()
                .flat_map(|l| l.iter())
                .any(|i| i.name.as_deref() == Some(n))
            || f.iter()
                .flat_map(|l| l.iter())
                .any(|i| i.name.as_deref() == Some(n))
    };
    while let Some(name) = todo.pop() {
        if !done.contains(&name) && is_folder(src, &name) {
            todo.extend(items_in(src, &name));
            let mut added = false;
            for f in src.dom.folders.iter().flat_map(|l| l.iter()) {
                if let Some(n) = f.name.as_deref()
                    && holds(&name, n)
                    && !has_item(&new, n)
                {
                    new.dom
                        .folders
                        .get_or_insert_with(|| List::new("folders"))
                        .push(f.clone());
                    added = true;
                }
            }
            if added {
                done.push(name);
            }
            continue;
        }
        if done.contains(&name) || has(&new, &media, &fonts, &name) {
            continue;
        }
        if let Some(path) = file_of(src, &name) {
            let file = src.symbols[&path].clone();
            let (mut syms, mut meds) = (Vec::new(), Vec::new());
            if let Some(t) = file.item.timeline() {
                timeline_uses(t, &mut syms, &mut meds, &mut faces);
            }
            todo.extend(syms);
            todo.extend(meds);
            let inc = src
                .dom
                .symbols
                .iter()
                .flat_map(|l| l.iter())
                .find(|i| i.href.as_deref() == Some(path.trim_start_matches("LIBRARY/")))
                .cloned()
                .unwrap_or_else(|| Include {
                    href: Some(href(&name)),
                    ..Default::default()
                });
            // Data files its XML names (a component's live preview, a compiled clip's SWF).
            fn hrefs(e: &ide_xfl::xml::Element, out: &mut Vec<String>) {
                out.extend(e.attrs.iter().map(|(_, v)| v.clone()));
                for c in &e.children {
                    if let ide_xfl::xml::Node::Element(x) = c {
                        hrefs(x, out);
                    }
                }
            }
            let mut vals = Vec::new();
            hrefs(&ide_model::XmlNode::to_xml(&file.item), &mut vals);
            for v in vals {
                let key = format!("bin/{v}");
                if let Some(bytes) = src.other.files.get(&key)
                    && !new.other.files.contains_key(&key)
                    && !media_files.iter().any(|(p, _)| *p == key)
                {
                    media_files.push((key, Some(bytes.clone())));
                }
            }
            new.symbols.insert(path, file);
            put_include(&mut new, inc);
        } else if let Some(bytes) = src.other.files.get(&format!("LIBRARY/{}", href(&name)))
            && !new
                .other
                .files
                .contains_key(&format!("LIBRARY/{}", href(&name)))
        {
            // An item kept as XML (a component, a compiled clip): what it names comes too.
            fn scan(e: &ide_xfl::xml::Element, items: &mut Vec<String>, vals: &mut Vec<String>) {
                for (k, v) in &e.attrs {
                    if k == "libraryItemName" || k == "soundName" {
                        items.push(v.clone());
                    }
                    vals.push(v.clone());
                }
                for c in &e.children {
                    if let ide_xfl::xml::Node::Element(x) = c {
                        scan(x, items, vals);
                    }
                }
            }
            let (mut items, mut vals) = (Vec::new(), Vec::new());
            if let Ok(x) = ide_xfl::xml::parse(bytes) {
                scan(&x, &mut items, &mut vals);
            }
            todo.extend(items);
            for v in vals {
                let key = format!("bin/{v}");
                if let Some(b) = src.other.files.get(&key)
                    && !new.other.files.contains_key(&key)
                    && !media_files.iter().any(|(p, _)| *p == key)
                {
                    media_files.push((key, Some(b.clone())));
                }
            }
            media_files.push((format!("LIBRARY/{}", href(&name)), Some(bytes.clone())));
            new.other
                .files
                .insert(format!("LIBRARY/{}", href(&name)), bytes.clone());
            let h = href(&name);
            let inc = src
                .dom
                .symbols
                .iter()
                .flat_map(|l| l.iter())
                .find(|i| i.href.as_deref() == Some(h.as_str()))
                .cloned()
                .unwrap_or_else(|| Include {
                    href: Some(h.clone()),
                    ..Default::default()
                });
            put_include(&mut new, inc);
        } else if let Some(m) = src
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|i| i.name.as_deref() == Some(name.as_str()))
        {
            let mut m = m.clone();
            // Its data file, renamed if this document has another one by that name.
            for data in [&mut m.bitmap_data_href, &mut m.sound_data_href] {
                let Some(h) = data.clone() else { continue };
                let Some(bytes) = src.other.files.get(&format!("bin/{h}")).cloned() else {
                    continue;
                };
                let mut to = h.clone();
                let mut k = 1;
                while new
                    .other
                    .files
                    .get(&format!("bin/{to}"))
                    .is_some_and(|b| *b != bytes)
                    || media_files
                        .iter()
                        .any(|(p, b)| *p == format!("bin/{to}") && b.as_ref() != Some(&bytes))
                {
                    to = format!("{k} {h}");
                    k += 1;
                }
                *data = Some(to.clone());
                media_files.push((format!("bin/{to}"), Some(bytes)));
            }
            // Other data files it names (a compiled clip's SWFs and SWC cache).
            fn all(e: &ide_xfl::xml::Element, out: &mut Vec<String>) {
                out.extend(e.attrs.iter().map(|(_, v)| v.clone()));
                for c in &e.children {
                    if let ide_xfl::xml::Node::Element(x) = c {
                        all(x, out);
                    }
                }
            }
            let mut vals = Vec::new();
            all(&ide_model::XmlNode::to_xml(&m), &mut vals);
            for v in vals {
                let key = format!("bin/{v}");
                if let Some(b) = src.other.files.get(&key)
                    && !new.other.files.contains_key(&key)
                    && !media_files.iter().any(|(p, _)| *p == key)
                {
                    media_files.push((key, Some(b.clone())));
                }
            }
            // A compiled clip's SWC entry (by hashKey) and file.
            if let Some(key) = ide_model::XmlNode::to_xml(&m)
                .attr("hashKey")
                .map(str::to_owned)
            {
                swcs.push(key);
            }
            media.get_or_insert_with(|| List::new("media")).push(m);
        } else if let Some(f) = src
            .dom
            .fonts
            .iter()
            .flat_map(|l| l.iter())
            .find(|i| i.name.as_deref() == Some(name.as_str()))
        {
            fonts
                .get_or_insert_with(|| List::new("fonts"))
                .push(f.clone());
        } else {
            continue;
        }
        // Its folders.
        let mut folder = folder_of(&name).trim_end_matches('/').to_owned();
        while !folder.is_empty() {
            if !is_folder(&new, &folder) {
                let mut f = src
                    .dom
                    .folders
                    .iter()
                    .flat_map(|l| l.iter())
                    .find(|i| i.name.as_deref() == Some(folder.as_str()))
                    .cloned()
                    .unwrap_or_default();
                f.name = Some(folder.clone());
                new.dom
                    .folders
                    .get_or_insert_with(|| List::new("folders"))
                    .push(f);
            }
            folder = folder_of(&folder).trim_end_matches('/').to_owned();
        }
        done.push(name.clone());
        // Font symbols the copied text uses, by name.
        for face in std::mem::take(&mut faces) {
            for f in src.dom.fonts.iter().flat_map(|l| l.iter()) {
                if f.name.as_deref() == Some(face.as_str())
                    || f.font.as_deref() == Some(face.as_str()) && !carry_font(&new, &mut fonts, f)
                {
                    todo.extend(f.name.clone());
                }
            }
        }
    }
    if done.is_empty() {
        return Err(Error::NoSymbol);
    }
    let mut cmds = match diff(doc, &new) {
        Command::Batch(c) => c,
        c => vec![c],
    };
    if media != doc.dom.media || !media_files.is_empty() {
        cmds.push(Command::SetLibrary {
            media,
            files: media_files,
        });
    }
    if fonts != doc.dom.fonts {
        cmds.push(Command::SetFonts(fonts));
    }
    // `<swcCache>`: the copied compiled clips' SWC entries, after this document's own.
    let cache = |d: &Document| {
        d.dom.extra.children.iter().find_map(|(i, n)| match n {
            ide_xfl::xml::Node::Element(e) if e.name == "swcCache" => Some((*i, e.clone())),
            _ => None,
        })
    };
    if let Some((at, from)) = cache(src) {
        let (at, mut to) = cache(doc).unwrap_or((
            at,
            ide_xfl::xml::Element {
                name: "swcCache".into(),
                ..Default::default()
            },
        ));
        let mut added = false;
        for c in &from.children {
            let ide_xfl::xml::Node::Element(swc) = c else {
                continue;
            };
            let Some(key) = swc.attr("hashKey") else {
                continue;
            };
            let have = to.children.iter().any(
                |n| matches!(n, ide_xfl::xml::Node::Element(e) if e.attr("hashKey") == Some(key)),
            );
            if have || !swcs.iter().any(|k| k == key) {
                continue;
            }
            if let Some(h) = swc.attr("href")
                && let Some(b) = src.other.files.get(&format!("bin/{h}"))
            {
                media_files_extra.push((format!("bin/{h}"), Some(b.clone())));
            }
            to.children.push(c.clone());
            added = true;
        }
        if added {
            cmds.push(Command::SetDocumentChild {
                name: "swcCache".into(),
                child: Some((at, to)),
            });
        }
    }
    if !media_files_extra.is_empty() {
        cmds.push(Command::SetLibrary {
            media: cmds
                .iter()
                .rev()
                .find_map(|c| match c {
                    Command::SetLibrary { media, .. } => Some(media.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| doc.dom.media.clone()),
            files: media_files_extra,
        });
    }
    Ok((Command::Batch(cmds), done))
}

/// What an import does with items this library already has (by full name) when they differ from the
/// source's: legacy 5.5's Resolve Library Conflict dialog.
/// Identical items are reused without asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Conflict {
    /// "Don't replace existing items" (the dialog's default, not remembered).
    #[default]
    Keep,
    /// "Replace existing items": every item the import brings that the library has is
    /// replaced (identical ones too); instances keep their names and show the new contents.
    Replace,
    /// "Put duplicate items into a folder": the items the import brings that this library already
    /// has (identical or not) go into [`DUPLICATE_FOLDER`] under their own names, without their
    /// folders; new ones keep their names.
    Folder,
}

/// Where [`Conflict::Folder`] puts the items.
pub const DUPLICATE_FOLDER: &str = "Duplicate Items Folder";

/// The items that importing `names` from `src` brings: them and what they use.
pub fn import_closure(src: &Document, names: &[String]) -> Vec<String> {
    let mut empty = src.clone();
    empty.symbols.clear();
    empty.dom.symbols = None;
    empty.dom.media = None;
    empty.dom.fonts = None;
    empty.dom.folders = None;
    empty
        .other
        .files
        .retain(|k, _| !k.starts_with("LIBRARY/") && !k.starts_with("bin/"));
    import(&empty, src, names)
        .map(|(_, d)| d)
        .unwrap_or_default()
}

/// Whether `doc` has an item named `n` (None if not) and it differs from `src`'s.
fn differs(doc: &Document, src: &Document, n: &str) -> Option<bool> {
    if let Some(a) = file_of(src, n) {
        return match file_of(doc, n) {
            Some(b) => Some(src.symbols[&a] != doc.symbols[&b]),
            None => has_item(doc, n).then_some(true),
        };
    }
    let find = |l: &Option<List<LibItem>>| {
        l.iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(n))
            .cloned()
    };
    if let Some(a) = find(&src.dom.media) {
        let Some(b) = find(&doc.dom.media) else {
            return has_item(doc, n).then_some(true);
        };
        let data = |d: &Document, m: &LibItem| -> Vec<Option<ide_model::Shared<Vec<u8>>>> {
            [&m.bitmap_data_href, &m.sound_data_href, &m.video_data_href]
                .into_iter()
                .map(|h| {
                    h.as_ref()
                        .and_then(|h| d.other.files.get(&format!("bin/{h}")).cloned())
                })
                .collect()
        };
        let strip = |mut m: LibItem| {
            m.bitmap_data_href = None;
            m.sound_data_href = None;
            m.video_data_href = None;
            m
        };
        let changed = data(src, &a) != data(doc, &b) || strip(a) != strip(b);
        return Some(changed);
    }
    if let Some(a) = find(&src.dom.fonts) {
        return match find(&doc.dom.fonts) {
            Some(b) => Some(a != b),
            None => has_item(doc, n).then_some(true),
        };
    }
    let key = format!("LIBRARY/{}", href(n));
    let a = src.other.files.get(&key)?;
    match doc.other.files.get(&key) {
        Some(b) => Some(a != b),
        None => has_item(doc, n).then_some(true),
    }
}

/// The items importing `names` from `src` brings that this library has with other contents: when
/// there are any, legacy 5.5 asks how to resolve them ([`Conflict`]).
pub fn import_conflicts(doc: &Document, src: &Document, names: &[String]) -> Vec<String> {
    import_closure(src, names)
        .into_iter()
        // An armature's outline isn't seen in the Library: it comes under a free name.
        .filter(|n| differs(doc, src, n) == Some(true) && !is_outline(src, n))
        .collect()
}

/// Whether `name` is the hidden symbol a shape armature shows its outline by.
fn is_outline(doc: &Document, name: &str) -> bool {
    file_of(doc, name)
        .is_some_and(|p| doc.symbols[&p].item.symbol_type.as_deref() == Some("ik container"))
}

/// [`import`] with conflicts resolved `how`. Returns the command, the items brought and
/// `names` as they are called in this library afterwards.
pub fn import_resolved(
    doc: &Document,
    src: &Document,
    names: &[String],
    how: Conflict,
) -> Result<(Command, Vec<String>, Vec<String>), Error> {
    let outline = (import_closure(src, names).into_iter())
        .find(|n| is_outline(src, n) && differs(doc, src, n) == Some(true));
    if let Some(n) = outline {
        let mut s2 = src.clone();
        let to = (std::iter::once(copy_name(doc, &n)))
            .chain((2..).map(|k| format!("{n} copy {k}")))
            .find(|t| !crate::symbol::name_taken(doc, t) && !crate::symbol::name_taken(src, t))
            .ok_or(Error::NameTaken)?;
        rename_item(&mut s2, &n, &to);
        let names: Vec<String> = (names.iter())
            .map(|x| if *x == n { to.clone() } else { x.clone() })
            .collect();
        return import_resolved(doc, &s2, &names, how);
    }
    match how {
        Conflict::Keep => import(doc, src, names).map(|(c, d)| (c, d, names.to_vec())),
        Conflict::Replace => {
            let mut base = doc.clone();
            let mut gone_files = Vec::new();
            for n in import_closure(src, names) {
                if differs(doc, src, &n).is_none() {
                    continue;
                }
                if let Some(p) = file_of(&base, &n) {
                    base.symbols.remove(&p);
                }
                take_include(&mut base, &n);
                for l in [&mut base.dom.media, &mut base.dom.fonts] {
                    if let Some(list) = l.as_mut() {
                        list.items.retain(
                            |it| !matches!(it, Item::Typed(m) if m.name.as_deref() == Some(n.as_str())),
                        );
                        if list.items.is_empty() {
                            *l = None;
                        }
                    }
                }
                let key = format!("LIBRARY/{}", href(&n));
                if base.other.files.remove(&key).is_some() {
                    gone_files.push((key, None));
                }
            }
            let mut cmds = vec![diff(doc, &base)];
            if !gone_files.is_empty() {
                cmds.push(Command::SetLibrary {
                    media: base.dom.media.clone(),
                    files: gone_files,
                });
            }
            let (c, done) = import(&base, src, names)?;
            cmds.push(c);
            Ok((Command::Batch(cmds), done, names.to_vec()))
        }
        Conflict::Folder => {
            let mut s2 = src.clone();
            let mut map: Vec<(String, String)> = Vec::new();
            for n in import_closure(src, names) {
                if differs(doc, src, &n).is_none() {
                    continue;
                }
                let leaf = n.rsplit('/').next().unwrap_or(&n);
                let mut to = format!("{DUPLICATE_FOLDER}/{leaf}");
                let mut k = 2;
                while to != n && crate::symbol::name_taken(&s2, &to) {
                    to = format!("{DUPLICATE_FOLDER}/{leaf} {k}");
                    k += 1;
                }
                if to == n {
                } else if file_of(&s2, &n).is_some() {
                    rename_item(&mut s2, &n, &to);
                } else if is_media(&s2, &n) {
                    rename_media(&mut s2, &n, &to);
                } else {
                    continue;
                }
                map.push((n, to));
            }
            let renamed: Vec<String> = names
                .iter()
                .map(|n| {
                    map.iter()
                        .find(|(a, _)| a == n)
                        .map_or_else(|| n.clone(), |(_, b)| b.clone())
                })
                .collect();
            import(doc, &s2, &renamed).map(|(c, d)| (c, d, renamed))
        }
    }
}

/// A symbol's authortime sharing source (Symbol Properties ▸ Authortime Sharing): the source
/// document (`sourceFlashFilepath`, as written), the symbol in it, and Update automatically.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceLink {
    pub file: String,
    pub symbol: String,
    pub auto: bool,
}

/// Symbol `name`'s authortime sharing source, if it has one.
pub fn source_link(doc: &Document, name: &str) -> Option<SourceLink> {
    let it = &doc.symbols.get(&file_of(doc, name)?)?.item;
    Some(SourceLink {
        file: it.source_fla_filepath.clone()?,
        symbol: it.source_library_item_href.clone()?,
        auto: it.source_auto_update == Some(true),
    })
}

/// Links symbol `name` to symbol `link.symbol` of `src` (the document `link.file` names), as legacy
/// 5.5's Symbol Properties ▸ Authortime Sharing does: the symbol takes the source symbol's contents
/// (its own type, linkage and instances kept), the items those use coming along as an import brings
/// them; `sourceFlashFilepath`, `sourceLibraryItemHRef`, `sourceLastModified` (the source's
/// `lastModified`), `sourceAutoUpdate` (only when on) and `sourceItemID` (the source's `itemID`)
/// are written.
pub fn link_source(
    doc: &Document,
    name: &str,
    src: &Document,
    link: &SourceLink,
    now: u64,
) -> Result<Command, Error> {
    let from = file_of(src, &link.symbol).ok_or(Error::NoSymbol)?;
    let from = src.symbols[&from].item.clone();
    // What the source symbol uses (not itself).
    let (mut syms, mut meds, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(t) = from.timeline() {
        timeline_uses(t, &mut syms, &mut meds, &mut faces);
    }
    let mut uses: Vec<String> = syms.into_iter().chain(meds).collect();
    uses.retain(|n| n != &link.symbol && n != name);
    uses.sort();
    uses.dedup();
    let mut cmds = Vec::new();
    let mut base = doc.clone();
    // Items this library already has keep theirs (nothing new: no import).
    if let Ok((c, _)) = import(doc, src, &uses) {
        crate::apply(&mut base, &c)?;
        cmds.push(c);
    }
    let path = file_of(&base, name).ok_or(Error::NoSymbol)?;
    let mut new = base.clone();
    let mut inc = take_include(&mut new, name).ok_or(Error::NoSymbol)?;
    let it = &mut new.symbols.get_mut(&path).ok_or(Error::NoSymbol)?.item;
    let leaf = name.rsplit('/').next().unwrap_or(name).to_owned();
    it.timeline = from.timeline.clone();
    if let Some(t) = it.timeline.as_mut().and_then(|l| l.items.first_mut())
        && let Item::Typed(t) = t
    {
        t.name = Some(leaf);
    }
    it.source_fla_filepath = Some(link.file.clone());
    it.source_library_item_href = Some(link.symbol.clone());
    it.source_last_modified = from.last_modified;
    it.source_auto_update = link.auto.then_some(true);
    it.source_item_id = from.item_id.clone();
    it.meta.place_before(
        &[
            "sourceFlashFilepath",
            "sourceLibraryItemHRef",
            "sourceLastModified",
            "sourceAutoUpdate",
        ],
        "lastModified",
    );
    it.meta.place_before(&["lastModified"], "");
    it.meta.place_before(&["sourceItemID"], "");
    it.last_modified = Some(now);
    inc.last_modified = Some(now);
    put_include(&mut new, inc);
    cmds.push(diff(&base, &new));
    Ok(Command::Batch(cmds))
}

/// Library ▸ Update… for a symbol shared at authortime: its source symbol's contents again when the
/// source is newer than the symbol itself (`lastModified`; legacy 5.5 changes nothing otherwise,
/// though it says updated). `None`: nothing to do.
pub fn update_from_source(
    doc: &Document,
    name: &str,
    src: &Document,
    now: u64,
) -> Option<Result<Command, Error>> {
    let link = source_link(doc, name)?;
    let mine = doc
        .symbols
        .get(&file_of(doc, name)?)?
        .item
        .last_modified
        .unwrap_or(0);
    let theirs = src
        .symbols
        .get(&file_of(src, &link.symbol)?)?
        .item
        .last_modified
        .unwrap_or(0);
    (theirs > mine).then(|| link_source(doc, name, src, &link, now))
}

/// Symbol Properties ▸ Authortime Sharing turned off (no source).
pub fn unlink_source(doc: &Document, name: &str, now: u64) -> Result<Command, Error> {
    let path = file_of(doc, name).ok_or(Error::NoSymbol)?;
    let mut new = doc.clone();
    let mut inc = take_include(&mut new, name).ok_or(Error::NoSymbol)?;
    let it = &mut new.symbols.get_mut(&path).ok_or(Error::NoSymbol)?.item;
    it.source_fla_filepath = None;
    it.source_library_item_href = None;
    it.source_last_modified = None;
    it.source_auto_update = None;
    it.source_item_id = None;
    it.last_modified = Some(now);
    inc.last_modified = Some(now);
    put_include(&mut new, inc);
    Ok(diff(doc, &new))
}

/// Sets symbol `name`'s Update automatically.
pub fn set_source_auto(doc: &Document, name: &str, auto: bool) -> Result<Command, Error> {
    let path = file_of(doc, name).ok_or(Error::NoSymbol)?;
    let mut new = doc.clone();
    let it = &mut new.symbols.get_mut(&path).ok_or(Error::NoSymbol)?.item;
    it.source_auto_update = auto.then_some(true);
    it.meta.place_before(&["sourceAutoUpdate"], "lastModified");
    Ok(diff(doc, &new))
}

#[cfg(test)]
mod import_tests {
    use super::*;

    /// Authortime sharing: box takes star's contents and what they use (inner), the source
    /// attributes written; Update only when the source is newer.
    #[test]
    fn link_source_takes_the_source_symbol() {
        let apply = |doc: &mut Document, c: Command| {
            crate::apply(doc, &c).unwrap();
        };
        let mut src = Document::new_blank("src");
        for n in ["star", "inner"] {
            let (c, _) = new_symbol(&src, Some(n), Kind::MovieClip, 5).unwrap();
            apply(&mut src, c);
        }
        let in_star = crate::FramePath {
            timeline: TimelineRef::Symbol("star".into()),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        let (c, _) = add_to_stage(&src, &in_star, "inner", (1.0, 2.0)).unwrap();
        apply(&mut src, c);
        let star_id = src.symbols[&file_of(&src, "star").unwrap()]
            .item
            .item_id
            .clone();
        let mut doc = Document::new_blank("dst");
        let (c, _) = new_symbol(&doc, Some("box"), Kind::Graphic, 1).unwrap();
        apply(&mut doc, c);
        let link = SourceLink {
            file: "/tmp/src.fla".into(),
            symbol: "star".into(),
            auto: false,
        };
        let c = link_source(&doc, "box", &src, &link, 9).unwrap();
        apply(&mut doc, c);
        let it = &doc.symbols[&file_of(&doc, "box").unwrap()].item;
        assert_eq!(
            it.symbol_type.as_deref(),
            Some("graphic"),
            "its own type kept"
        );
        assert_eq!(it.timeline().unwrap().name.as_deref(), Some("box"));
        assert!(
            file_of(&doc, "inner").is_some(),
            "what star uses comes along"
        );
        assert_eq!(it.source_fla_filepath.as_deref(), Some("/tmp/src.fla"));
        assert_eq!(it.source_library_item_href.as_deref(), Some("star"));
        assert_eq!(it.source_last_modified, Some(5));
        assert_eq!(it.source_auto_update, None);
        assert_eq!(it.source_item_id, star_id);
        assert_eq!(it.last_modified, Some(9));
        assert_eq!(source_link(&doc, "box"), Some(link));
        // The source no newer than box: nothing; newer: updated.
        assert!(update_from_source(&doc, "box", &src, 10).is_none());
        let p = file_of(&src, "star").unwrap();
        src.symbols.get_mut(&p).unwrap().item.last_modified = Some(20);
        let c = update_from_source(&doc, "box", &src, 21).unwrap().unwrap();
        apply(&mut doc, c);
        let it = &doc.symbols[&file_of(&doc, "box").unwrap()].item;
        assert_eq!(
            (it.source_last_modified, it.last_modified),
            (Some(20), Some(21))
        );
        let c = unlink_source(&doc, "box", 22).unwrap();
        apply(&mut doc, c);
        assert_eq!(source_link(&doc, "box"), None);
    }

    /// Select Unused Items: what no scene reaches, through the symbols it holds.
    #[test]
    fn unused_items_are_what_no_scene_reaches() {
        let mut doc = Document::new_blank("u");
        let apply = |doc: &mut Document, c: Command| {
            crate::apply(doc, &c).unwrap();
        };
        for n in ["Used", "Inner", "Unused"] {
            let (c, _) = new_symbol(&doc, Some(n), Kind::MovieClip, 1).unwrap();
            apply(&mut doc, c);
        }
        let (c, _) = new_video(&doc, Some("Clip"), 1).unwrap();
        apply(&mut doc, c);
        // Used on the stage; Inner inside Used.
        let stage = crate::FramePath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        let (c, _) = add_to_stage(&doc, &stage, "Used", (10.0, 10.0)).unwrap();
        apply(&mut doc, c);
        let inner = crate::FramePath {
            timeline: TimelineRef::Symbol("Used".into()),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        let (c, _) = add_to_stage(&doc, &inner, "Inner", (0.0, 0.0)).unwrap();
        apply(&mut doc, c);
        assert_eq!(
            unused_items(&doc),
            vec!["Clip".to_owned(), "Unused".to_owned()]
        );
        let (c, _) = add_to_stage(&doc, &stage, "Clip", (0.0, 0.0)).unwrap();
        apply(&mut doc, c);
        assert_eq!(unused_items(&doc), vec!["Unused".to_owned()]);
        // Use Count: Used twice on the stage, Inner once inside it; Unused not counted.
        let (c, _) = add_to_stage(&doc, &stage, "Used", (40.0, 10.0)).unwrap();
        apply(&mut doc, c);
        let n = use_counts(&doc);
        assert_eq!((n["Used"], n["Inner"], n["Clip"]), (2, 1, 1));
        assert!(!n.contains_key("Unused"));
    }

    /// A symbol comes with the symbols it holds and their folders; one already in the
    /// document keeps its own.
    #[test]
    fn import_follows_uses() {
        let mut src = Document::new_blank("src");
        let (c, _) = new_symbol(&src, Some("Inner"), Kind::MovieClip, 1).unwrap();
        crate::apply(&mut src, &c).unwrap();
        let (c, _) = new_symbol(&src, Some("Outer"), Kind::MovieClip, 1).unwrap();
        crate::apply(&mut src, &c).unwrap();
        let c = new_folder(&src, Some("Parts"), 1).unwrap().0;
        crate::apply(&mut src, &c).unwrap();
        let c = move_to_folder(&src, "Parts", "Inner").unwrap();
        crate::apply(&mut src, &c).unwrap();
        // Outer holds an instance of Parts/Inner.
        let path = file_of(&src, "Outer").unwrap();
        let mut file = src.symbols[&path].clone();
        let tl = file
            .item
            .timeline
            .as_mut()
            .unwrap()
            .iter_mut()
            .next()
            .unwrap();
        let f = tl
            .layers
            .as_mut()
            .unwrap()
            .iter_mut()
            .next()
            .unwrap()
            .frames
            .as_mut()
            .unwrap()
            .iter_mut()
            .next()
            .unwrap();
        f.elements
            .get_or_insert_with(|| List::new("elements"))
            .push(PageElement::SymbolInstance(
                ide_model::element::SymbolInstance {
                    library_item_name: Some("Parts/Inner".into()),
                    ..Default::default()
                },
            ));
        src.symbols.insert(path, file);
        let mut doc = Document::new_blank("doc");
        let (c, done) = import(&doc, &src, &["Outer".into()]).unwrap();
        crate::apply(&mut doc, &c).unwrap();
        assert_eq!(done, ["Outer", "Parts/Inner"]);
        assert!(is_folder(&doc, "Parts"));
        assert!(file_of(&doc, "Parts/Inner").is_some());
        // Again: nothing new.
        assert!(import(&doc, &src, &["Outer".into()]).is_err());
    }

    /// Symbol `outer` gets an instance of `inner` on its first frame.
    fn put(doc: &mut Document, outer: &str, inner: &str) {
        let path = file_of(doc, outer).unwrap();
        let mut file = doc.symbols[&path].clone();
        let tl = file
            .item
            .timeline
            .as_mut()
            .unwrap()
            .iter_mut()
            .next()
            .unwrap();
        let layer = tl.layers.as_mut().unwrap().iter_mut().next().unwrap();
        let f = layer.frames.as_mut().unwrap().iter_mut().next().unwrap();
        f.elements
            .get_or_insert_with(|| List::new("elements"))
            .push(PageElement::SymbolInstance(
                ide_model::element::SymbolInstance {
                    library_item_name: Some(inner.into()),
                    ..Default::default()
                },
            ));
        doc.symbols.insert(path, file);
    }

    fn uses_of(doc: &Document, name: &str) -> Vec<String> {
        let file = &doc.symbols[&file_of(doc, name).unwrap()];
        let (mut syms, mut meds, mut faces) = (Vec::new(), Vec::new(), Vec::new());
        timeline_uses(
            file.item.timeline().unwrap(),
            &mut syms,
            &mut meds,
            &mut faces,
        );
        syms
    }

    /// Items match by full name, identical ones are reused, differing ones are kept, replaced, or
    /// everything goes flat into "Duplicate Items Folder".
    #[test]
    fn import_conflicts_as_legacy() {
        let apply = |doc: &mut Document, c: Command| {
            crate::apply(doc, &c).unwrap();
        };
        // ext: Inner; Shapes/Box holding Inner; Solo holding Shapes/Box.
        let mut ext = Document::new_blank("ext");
        for n in ["Inner", "Box", "Solo"] {
            let (c, _) = new_symbol(&ext, Some(n), Kind::MovieClip, 1).unwrap();
            apply(&mut ext, c);
        }
        let c = new_folder(&ext, Some("Shapes"), 1).unwrap().0;
        apply(&mut ext, c);
        let c = move_to_folder(&ext, "Shapes", "Box").unwrap();
        apply(&mut ext, c);
        put(&mut ext, "Shapes/Box", "Inner");
        put(&mut ext, "Solo", "Shapes/Box");
        // tgt: its own Box, and a Solo holding something else.
        let mut tgt = Document::new_blank("tgt");
        for n in ["Box", "Solo"] {
            let (c, _) = new_symbol(&tgt, Some(n), Kind::Graphic, 2).unwrap();
            apply(&mut tgt, c);
        }
        put(&mut tgt, "Solo", "Box");
        let names = |n: &str| vec![n.to_owned()];
        // Shapes/Box is not Box: no conflict.
        assert_eq!(
            import_closure(&ext, &names("Shapes/Box")),
            ["Shapes/Box", "Inner"]
        );
        assert!(import_conflicts(&tgt, &ext, &names("Shapes/Box")).is_empty());
        let (c, _) = import(&tgt, &ext, &names("Shapes/Box")).unwrap();
        apply(&mut tgt, c);
        // Again: the same items, nothing to ask.
        assert!(import_conflicts(&tgt, &ext, &names("Shapes/Box")).is_empty());
        // Solo differs.
        assert_eq!(import_conflicts(&tgt, &ext, &names("Solo")), ["Solo"]);
        // Kept: nothing new comes (Shapes/Box and Inner are here already).
        assert!(import_resolved(&tgt, &ext, &names("Solo"), Conflict::Keep).is_err());
        // Duplicates into the folder, flat, with what they use.
        let mut dup = tgt.clone();
        let (c, done, placed) =
            import_resolved(&dup, &ext, &names("Solo"), Conflict::Folder).unwrap();
        apply(&mut dup, c);
        assert_eq!(placed, ["Duplicate Items Folder/Solo"]);
        assert_eq!(
            done,
            [
                "Duplicate Items Folder/Solo",
                "Duplicate Items Folder/Box",
                "Duplicate Items Folder/Inner"
            ]
        );
        assert!(is_folder(&dup, DUPLICATE_FOLDER));
        assert_eq!(
            uses_of(&dup, "Duplicate Items Folder/Solo"),
            ["Duplicate Items Folder/Box"]
        );
        assert_eq!(uses_of(&dup, "Solo"), ["Box"]);
        // Only what the library has goes into the folder (a paste): Shapes/Box and Inner are new
        // here.
        let mut fresh = Document::new_blank("fresh");
        let (c, _) = new_symbol(&fresh, Some("Solo"), Kind::Graphic, 3).unwrap();
        apply(&mut fresh, c);
        let (c, done, placed) =
            import_resolved(&fresh, &ext, &names("Solo"), Conflict::Folder).unwrap();
        apply(&mut fresh, c);
        assert_eq!(placed, ["Duplicate Items Folder/Solo"]);
        assert_eq!(done, ["Duplicate Items Folder/Solo", "Shapes/Box", "Inner"]);
        assert_eq!(
            uses_of(&fresh, "Duplicate Items Folder/Solo"),
            ["Shapes/Box"]
        );
        // Replace: Solo is ext's now.
        let mut rep = tgt.clone();
        let (c, _, placed) =
            import_resolved(&rep, &ext, &names("Solo"), Conflict::Replace).unwrap();
        apply(&mut rep, c);
        assert_eq!(placed, ["Solo"]);
        assert_eq!(uses_of(&rep, "Solo"), ["Shapes/Box"]);
        assert!(import_conflicts(&rep, &ext, &names("Solo")).is_empty());
        assert_eq!(uses_of(&rep, "Box"), Vec::<String>::new());
    }
}

/// The components in a component document (`Components/User Interface.fla`): its
/// `DOMComponentItem`s, by name.
pub fn components(src: &Document) -> Vec<String> {
    let mut out: Vec<String> = src
        .symbols
        .values()
        .filter(|f| f.item.is_component())
        .filter_map(|f| f.item.name.clone())
        .collect();
    out.sort_by(|a, b| natural_cmp(&a.to_lowercase(), &b.to_lowercase()));
    out
}

/// The Components panel's add (`fl.componentsPanel.addItemToDocument`): component `name` of `src`
/// and what it uses copied into the library (unless there), and an instance centred on `at` in
/// `frame`, as legacy 5.5 places one: a `DOMComponentInstance` with the item's `parametersAsXML`, a
/// `uniqueID` two past the document's highest and its `dataBindingXML`. Returns the command and the
/// instance's index.
pub fn add_component(
    doc: &Document,
    src: &Document,
    name: &str,
    frame: &FramePath,
    scene_name: &str,
    at: (f64, f64),
) -> Result<(Command, usize), Error> {
    let path = file_of(src, name).ok_or(Error::NoSymbol)?;
    let sym = src.symbols[&path].item.clone();
    if !sym.is_component() {
        return Err(Error::NoSymbol);
    }
    let item = ide_model::XmlNode::to_xml(&sym);
    let mut cmds = Vec::new();
    let mut new = doc.clone();
    if let Ok((c, _)) = import(doc, src, &[name.to_owned()]) {
        crate::apply(&mut new, &c)?;
        cmds.push(c);
    }
    // The component's size: its first frame's avatar, measured in this document.
    let b = sym
        .timeline()
        .and_then(|t| {
            t.layers
                .as_ref()?
                .iter()
                .next()?
                .frames
                .as_ref()?
                .iter()
                .next()
                .cloned()
        })
        .and_then(|f| {
            f.elements
                .iter()
                .flat_map(|l| l.iter())
                .filter_map(|e| crate::symbol::element_bounds(&new, e, IDENT, 0))
                .reduce(|p, q| (p.0.min(q.0), p.1.min(q.1), p.2.max(q.2), p.3.max(q.3)))
        })
        .unwrap_or((0.0, 0.0, 2000.0, 440.0));
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    let tp = (tw((b.0 + b.2) / 40.0), tw((b.1 + b.3) / 40.0));
    // uniqueID: two past the highest in the document.
    fn ids(e: &ide_xfl::xml::Element, top: &mut u64) {
        if e.name == "DOMComponentInstance"
            && let Some(v) = e.attr("uniqueID").and_then(|v| v.parse().ok())
        {
            *top = (*top).max(v);
        }
        for c in &e.children {
            if let ide_xfl::xml::Node::Element(x) = c {
                ids(x, top);
            }
        }
    }
    // (Counted in the document as it was: what the import brings doesn't count, cp_list.)
    let mut top = crate::databinding::top_bound_id(doc);
    ids(&ide_model::XmlNode::to_xml(&doc.dom), &mut top);
    for f in doc.symbols.values() {
        ids(&ide_model::XmlNode::to_xml(&f.item), &mut top);
    }
    let id = top + 2;
    // What the import brought, as legacy 5.5 keeps it (cp_*): the items without their link to the
    // component document (sourceLibraryItemHRef, sourceLastModified), copied component paths under
    // the new instance's ID, the folders in name order.
    let mut changed = Vec::new();
    for (path, f) in &new.symbols {
        if doc.symbols.contains_key(path) {
            continue;
        }
        let mut x = ide_model::XmlNode::to_xml(&f.item);
        let before = x.clone();
        x.attrs
            .retain(|(k, _)| k != "sourceLibraryItemHRef" && k != "sourceLastModified");
        fn paths(e: &mut ide_xfl::xml::Element, id: u64) {
            for c in e.children.iter_mut() {
                match c {
                    ide_xfl::xml::Node::Element(x) => paths(x, id),
                    ide_xfl::xml::Node::CData(t) => {
                        if let Some(i) = t.find("oldCopiedComponentPath='") {
                            let start = i + "oldCopiedComponentPath='".len();
                            // A nested path ("329.20": parent, then own ID).
                            if let Some(dot) = t[start..].find(['.', '\''])
                                && t[start + dot..].starts_with('.')
                            {
                                t.replace_range(start..start + dot, &id.to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        paths(&mut x, id);
        // Numbers rewritten as legacy 5.5 writes them: two-digit exponents (1.52587890625e-005 from
        // a converted binary document comes out 1.52587890625e-05).
        fn exponents(e: &mut ide_xfl::xml::Element) {
            for (_, v) in e.attrs.iter_mut() {
                if let Some(i) = v.find("e-0")
                    && v.len() == i + 5
                    && v[i + 3..].bytes().all(|b| b.is_ascii_digit())
                    && v[..i].parse::<f64>().is_ok()
                {
                    v.remove(i + 2);
                }
            }
            for c in e.children.iter_mut() {
                if let ide_xfl::xml::Node::Element(x) = c {
                    exponents(x);
                }
            }
        }
        exponents(&mut x);
        if x != before {
            let mut nf = f.clone();
            nf.item = ide_model::XmlNode::from_xml(&x);
            changed.push((path.clone(), Some(nf)));
        }
    }
    if !changed.is_empty() {
        let c = Command::SetSymbols {
            includes: new.dom.symbols.clone(),
            files: changed,
        };
        crate::apply(&mut new, &c)?;
        cmds.push(c);
    }
    if let Some(mut folders) = new.dom.folders.clone() {
        let key = |it: &Item<ide_model::LibItem>| match it {
            Item::Typed(l) => l.name.clone().unwrap_or_default().to_lowercase(),
            _ => String::new(),
        };
        folders.items.sort_by_key(key);
        if Some(&folders) != new.dom.folders.as_ref() {
            let c = Command::SetFolders(Some(folders));
            crate::apply(&mut new, &c)?;
            cmds.push(c);
        }
    }
    let params = item
        .child("parametersAsXML")
        .map(|p| p.text())
        .unwrap_or_default();
    let fmt = |v: f64| {
        let s = format!("{v}");
        s.strip_suffix(".0").map_or(s.clone(), str::to_owned)
    };
    let mut m = format!(
        "<Matrix tx=\"{}\" ty=\"{}\"/>",
        fmt(tw(at.0 - tp.0)),
        fmt(tw(at.1 - tp.1))
    );
    if tw(at.0 - tp.0) == 0.0 && tw(at.1 - tp.1) == 0.0 {
        m = "<Matrix/>".into();
    }
    let xml = format!(
        "<DOMComponentInstance libraryItemName=\"{name}\" uniqueID=\"{id}\"><matrix>{m}</matrix>\
         <transformationPoint><Point x=\"{}\" y=\"{}\"/></transformationPoint>\
         <dataBindingXML><![CDATA[<component metaDataFetched='true' schemaUrl='' \
         schemaOperation='' sceneRootLabel='{scene_name}' oldCopiedComponentPath='{id}'>\n</component>\n]]></dataBindingXML>\
         <parametersAsXML><![CDATA[{params}]]></parametersAsXML></DOMComponentInstance>",
        fmt(tp.0),
        fmt(tp.1),
    );
    let el = ide_xfl::xml::parse(xml.as_bytes()).map_err(|_| Error::Unsupported)?;
    let mut list = crate::frame_elements(&new, frame).ok_or(Error::NoElement)?;
    let index = list.items.len();
    list.items
        .push(Item::Typed(<PageElement as ide_model::XmlNode>::from_xml(
            &el,
        )));
    cmds.push(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    });
    Ok((Command::Batch(cmds), index))
}

#[cfg(test)]
mod component_tests {
    use super::*;

    /// A component document: a `DOMComponentItem` kept as XML using a compiled clip with an
    /// SWC cache entry.
    fn source() -> Document {
        let dom = r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" currentTimeline="1">
     <media>
          <DOMCompiledClipItem name="Shim" swfScmHRef="shim.swf" hashKey="K1"/>
     </media>
     <symbols>
          <Include href="Comp.xml"/>
     </symbols>
     <timelines>
          <DOMTimeline name="Scene 1"><layers><DOMLayer name="Layer 1"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer></layers></DOMTimeline>
     </timelines>
     <swcCache>
          <Swc hashKey="K1" href="shim.swc"/>
          <Swc hashKey="K2" href="other.swc"/>
     </swcCache>
</DOMDocument>"#;
        let comp = r#"<DOMComponentItem xmlns="http://ns.adobe.com/xfl/2008/" name="Comp" livePreviewScmHRef="lp.swf"><timeline><DOMTimeline name="Comp"><layers><DOMLayer name="a"><frames><DOMFrame index="0"><elements><DOMCompiledClipInstance libraryItemName="Shim"/></elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline></timeline><parametersAsXML><![CDATA[<property id="x"/>]]></parametersAsXML></DOMComponentItem>"#;
        let files = [
            ("DOMDocument.xml".to_owned(), dom.as_bytes().to_vec()),
            ("LIBRARY/Comp.xml".to_owned(), comp.as_bytes().to_vec()),
            ("bin/shim.swf".to_owned(), b"swf".to_vec()),
            ("bin/shim.swc".to_owned(), b"swc".to_vec()),
            ("bin/other.swc".to_owned(), b"no".to_vec()),
            ("bin/lp.swf".to_owned(), b"lp".to_vec()),
        ];
        Document::load(&ide_xfl::XflFiles::from_files(files)).unwrap()
    }

    #[test]
    fn add_component_copies_what_it_uses() {
        let src = source();
        assert_eq!(components(&src), ["Comp"]);
        let mut doc = Document::new_blank("d");
        let frame = FramePath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        for k in 0..2 {
            let (c, i) =
                add_component(&doc, &src, "Comp", &frame, "Scene 1", (100.0, 50.0)).unwrap();
            crate::apply(&mut doc, &c).unwrap();
            assert_eq!(i, k);
        }
        assert!(doc.symbols.contains_key("LIBRARY/Comp.xml"));
        for f in ["bin/shim.swf", "bin/shim.swc", "bin/lp.swf"] {
            assert!(doc.other.files.contains_key(f), "{f}");
        }
        assert!(!doc.other.files.contains_key("bin/other.swc"));
        let xml = String::from_utf8(doc.save().get("DOMDocument.xml").unwrap().to_vec()).unwrap();
        assert!(
            xml.contains(r#"<Swc hashKey="K1" href="shim.swc"/>"#),
            "{xml}"
        );
        assert!(!xml.contains("K2"));
        assert!(xml.contains(r#"<DOMComponentInstance libraryItemName="Comp" uniqueID="2">"#));
        assert!(xml.contains(r#"<DOMComponentInstance libraryItemName="Comp" uniqueID="4">"#));
        assert!(xml.contains(r#"<property id="x"/>"#));
    }
}

#[cfg(test)]
mod scale_grid_tests {
    use super::*;

    /// Default guides as legacy 5.5 places them.
    #[test]
    fn default_guides_are_a_quarter_in() {
        // 100 × 40 px from the origin.
        assert_eq!(
            default_scale_grid([0.0, 0.0, 2000.0, 800.0]),
            [25.0, 10.0, 75.0, 30.0]
        );
        // 33.3 × 17.7 px: the quarter rounds down to whole twips.
        assert_eq!(
            default_scale_grid([0.0, 0.0, 666.0, 354.0]),
            [8.3, 4.4, 25.0, 13.3]
        );
        // A 4 px stroke around 100 × 40 px.
        assert_eq!(
            default_scale_grid([-40.0, -40.0, 2040.0, 840.0]),
            [24.0, 9.0, 76.0, 31.0]
        );
    }

    #[test]
    fn set_and_remove() {
        let mut doc = Document::new_blank("d");
        let (c, _) = new_symbol(&doc, Some("Box"), Kind::MovieClip, 1).unwrap();
        crate::apply(&mut doc, &c).unwrap();
        assert_eq!(scale_grid(&doc, "Box"), None);
        let c = set_scale_grid(&doc, "Box", Some([-40.3, -20.07, 40.0, 21.5]), 2).unwrap();
        crate::apply(&mut doc, &c).unwrap();
        // Whole twips, as legacy 5.5 saves them.
        assert_eq!(scale_grid(&doc, "Box"), Some([-40.3, -20.05, 40.0, 21.5]));
        // Changing the type keeps them (as legacy 5.5 does).
        let c = set_properties(&doc, "Box", Some(Kind::Graphic), None, 3).unwrap();
        crate::apply(&mut doc, &c).unwrap();
        assert!(scale_grid(&doc, "Box").is_some());
        let c = set_scale_grid(&doc, "Box", None, 4).unwrap();
        crate::apply(&mut doc, &c).unwrap();
        assert_eq!(scale_grid(&doc, "Box"), None);
    }
}
