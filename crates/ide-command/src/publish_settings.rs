//! File ▸ Publish Settings: the document's `PublishSettings.xml`, read and changed in its
//! current profile, keeping everything else (other profiles, unknown values) as it was.
//!
//! Values are the file's own strings (`"1"`, `"FlashPlayer10.2"`, …). What legacy 5.5's dialog
//! writes for each choice was measured.

use ide_xfl::xml::{Element, Node, XmlDoc};

/// A Player choice: its name in the dialog and how legacy 5.5 stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Player {
    pub label: &'static str,
    /// `<Version>`: the SWF version.
    pub version: u8,
    /// `<ExternalPlayer>` (empty for SWF Player 5 to 9).
    pub external: &'static str,
    /// The ActionScript versions it runs, oldest first.
    pub scripts: &'static [u8],
}

/// The Player list, in the dialog's order: legacy 5.5's, and the desktop players after it.
pub const PLAYERS: &[Player] = &[
    p("SWF Player 5", 5, "", &[1]),
    p("SWF Player 6", 6, "", &[1, 2]),
    p("SWF Player 7", 7, "", &[1, 2]),
    p("SWF Player 8", 8, "", &[1, 2]),
    p("SWF Player 9", 9, "", &[1, 2, 3]),
    p("SWF Player 10 & 10.1", 10, "FlashPlayer10", &[1, 2, 3]),
    p("SWF Player 10.2", 11, "FlashPlayer10.2", &[1, 2, 3]),
    // Players after legacy 5.5's: crates/playerglobal has their classes.
    p("SWF Player 10.3", 12, "FlashPlayer10.3", &[1, 2, 3]),
    p("SWF Player 11.0", 13, "FlashPlayer11.0", &[1, 2, 3]),
    p("SWF Player 11.1", 14, "FlashPlayer11.1", &[1, 2, 3]),
    p("SWF Player 11.2", 15, "FlashPlayer11.2", &[1, 2, 3]),
    p("SWF Player 11.3", 16, "FlashPlayer11.3", &[1, 2, 3]),
    p("SWF Player 11.4", 17, "FlashPlayer11.4", &[1, 2, 3]),
    p("SWF Player 11.5", 18, "FlashPlayer11.5", &[1, 2, 3]),
    p("SWF Player 11.6", 19, "FlashPlayer11.6", &[1, 2, 3]),
    p("SWF Player 11.7", 20, "FlashPlayer11.7", &[1, 2, 3]),
    p("SWF Player 11.8", 21, "FlashPlayer11.8", &[1, 2, 3]),
    p("SWF Player 11.9", 22, "FlashPlayer11.9", &[1, 2, 3]),
    p("AIR 2.5", 10, "AdobeAIR2_5", &[3]),
    p("AIR 2.6", 11, "AdobeAIR2_6", &[3]),
    p("AIR for iOS", 11, "PFI1_0", &[3]),
    p("AIR for Android", 11, "android_0", &[3]),
    p("SWF Lite 1.0", 4, "FlashLite", &[1]),
    p("SWF Lite 1.1", 4, "FlashLite11", &[1]),
    p("SWF Lite 2.0", 7, "FlashLite20", &[1, 2]),
    p("SWF Lite 2.1", 7, "FlashLite21", &[1, 2]),
    p("SWF Lite 3.0", 8, "FlashLite30", &[1, 2]),
    p("SWF Lite 3.1", 8, "FlashLite31", &[1, 2]),
    p("SWF Lite 4.0", 10, "FlashLite40", &[3]),
];

const fn p(
    label: &'static str,
    version: u8,
    external: &'static str,
    scripts: &'static [u8],
) -> Player {
    Player {
        label,
        version,
        external,
        scripts,
    }
}

/// An output format: its checkbox in `PublishFormatProperties`, its file-name keys and
/// extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub label: &'static str,
    pub key: &'static str,
    pub ext: &'static str,
}

/// The format list, in the dialog's order (SWF and SWC under Publish, the rest under Other
/// Formats).
pub const FORMATS: &[Format] = &[
    f("SWF (.swf)", "flash", "swf"),
    f("SWC", "swc", "swc"),
    f("HTML Wrapper", "html", "html"),
    f("GIF Image", "gif", "gif"),
    f("JPEG Image", "jpeg", "jpg"),
    f("PNG Image", "png", "png"),
    f("Win Projector", "projectorWin", "exe"),
    f("Mac Projector", "projectorMac", "app"),
];

const fn f(label: &'static str, key: &'static str, ext: &'static str) -> Format {
    Format { label, key, ext }
}

pub const FORMAT_GROUP: &str = "PublishFormatProperties";
pub const SWF: &str = "PublishFlashProperties";
pub const HTML: &str = "PublishHtmlProperties";
pub const GIF: &str = "PublishGifProperties";
pub const JPEG: &str = "PublishJpegProperties";
pub const PNG: &str = "PublishPNGProperties";

/// The settings legacy 5.5 gives a new document named `stem`.
pub fn new_document(stem: &str) -> XmlDoc {
    let d = ide_model::Document::new_blank(&format!("{stem}.fla"));
    d.publish_settings
        .expect("the new-document template has Publish Settings")
}

fn profiles_of(x: &XmlDoc) -> impl Iterator<Item = &Element> {
    x.root.children_named("flash_profile")
}

/// The profiles' names, in file order.
pub fn profiles(x: &XmlDoc) -> Vec<String> {
    profiles_of(x)
        .map(|p| p.attr("name").unwrap_or_default().to_owned())
        .collect()
}

/// The current profile's index (the one marked `current="true"`, else the first).
pub fn current(x: &XmlDoc) -> usize {
    profiles_of(x)
        .position(|p| p.attr("current") == Some("true"))
        .unwrap_or(0)
}

fn profile_mut(x: &mut XmlDoc, i: usize) -> Option<&mut Element> {
    x.root
        .children
        .iter_mut()
        .filter_map(|n| match n {
            Node::Element(e) if e.name == "flash_profile" => Some(e),
            _ => None,
        })
        .nth(i)
}

/// A value of the current profile, `None` when the file doesn't have it.
pub fn get(x: &XmlDoc, group: &str, key: &str) -> Option<String> {
    let p = profiles_of(x).nth(current(x))?;
    Some(p.child(group)?.child(key)?.text())
}

/// Like [`get`], with `default` for a missing value.
pub fn get_or(x: &XmlDoc, group: &str, key: &str, default: &str) -> String {
    get(x, group, key).unwrap_or_else(|| default.to_owned())
}

/// Whether a `0`/`1` value is on (missing is `default`).
pub fn flag(x: &XmlDoc, group: &str, key: &str, default: bool) -> bool {
    get(x, group, key).map_or(default, |v| v.trim() != "0" && !v.trim().is_empty())
}

/// Sets a value of the current profile, adding the group or the value at the end when the file
/// lacks them (written `<a></a>` when empty, as legacy 5.5 does).
pub fn set(x: &mut XmlDoc, group: &str, key: &str, value: &str) {
    let i = current(x);
    let Some(p) = profile_mut(x, i) else { return };
    let g = child_mut(p, group);
    let e = child_mut(g, key);
    e.children = if value.is_empty() {
        Vec::new()
    } else {
        vec![Node::Text(value.to_owned())]
    };
    e.open_close = true;
}

pub fn set_flag(x: &mut XmlDoc, group: &str, key: &str, on: bool) {
    set(x, group, key, if on { "1" } else { "0" });
}

/// The child element `name`, added at the end when missing (the writer indents it).
fn child_mut<'a>(e: &'a mut Element, name: &str) -> &'a mut Element {
    let at = match e
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(c) if c.name == name))
    {
        Some(at) => at,
        None => {
            let mut c = Element::new(name);
            c.open_close = true;
            e.children.push(Node::Element(c));
            e.children.len() - 1
        }
    };
    match &mut e.children[at] {
        Node::Element(c) => c,
        _ => unreachable!("an element was found or added at {at}"),
    }
}

/// The current Player choice (`None` for a combination the list doesn't have).
pub fn player(x: &XmlDoc) -> Option<usize> {
    let version: u8 = get(x, SWF, "Version")?.trim().parse().ok()?;
    let external = get_or(x, SWF, "ExternalPlayer", "");
    PLAYERS
        .iter()
        .position(|p| p.version == version && p.external == external.trim())
        .or_else(|| {
            // Older files leave ExternalPlayer out for legacy 5.5's SWF Players, and some name one
            // the list hasn't (10.1). A later AIR isn't the player of its SWF version.
            let external = external.trim();
            let listed = PLAYERS.iter().any(|p| p.external == external);
            if !external.is_empty() && (listed || !external.starts_with("FlashPlayer")) {
                return None;
            }
            PLAYERS
                .iter()
                .position(|p| p.version == version && p.label.starts_with("SWF Player"))
        })
}

/// A Properties control legacy 5.5 offers only from some SWF version: below it FILTERS is left out,
/// Blending and Visible are greyed, and picking Cache as Bitmap or anti-alias for readability (or
/// custom) gives [`unsupported_text`] and changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Filters,
    Blending,
    CacheAsBitmap,
    /// Anti-alias for readability and custom anti-alias.
    ReadableText,
    /// Display ▸ Visible (SWF Player 10.2, for ActionScript 2.0 too).
    Visible,
}

impl Feature {
    /// The SWF version it needs.
    pub fn version(self) -> u8 {
        match self {
            Feature::Visible => 11,
            _ => 8,
        }
    }
}

/// The target SWF version (`x` `None`: a new document's, 11).
pub fn swf_version(x: Option<&XmlDoc>) -> u8 {
    x.and_then(|x| get(x, SWF, "Version"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(11)
}

/// Whether the target player has feature `f`.
pub fn supports(x: Option<&XmlDoc>, f: Feature) -> bool {
    swf_version(x) >= f.version()
}

/// The target player's name as the Player menu shows it.
fn player_name(x: Option<&XmlDoc>) -> String {
    match x.and_then(player) {
        Some(i) => PLAYERS[i].label.to_owned(),
        None => format!("SWF Player {}", swf_version(x)),
    }
}

/// Legacy 5.5's alert for feature `f` when the target player lacks it (its space before the full
/// stop kept).
pub fn unsupported_text(x: Option<&XmlDoc>, f: Feature) -> String {
    let need = PLAYERS
        .iter()
        .find(|p| p.version == f.version())
        .map_or("", |p| p.label);
    format!(
        "This feature is not supported by {} . To use this feature, you must target {need}.",
        player_name(x)
    )
}

/// The ActionScript version (1, 2 or 3).
pub fn script(x: &XmlDoc) -> u8 {
    get(x, SWF, "ActionScriptVersion")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(3)
}

/// Picks Player `i`; an ActionScript version it can't run becomes the newest it can (as legacy 5.5
/// switches ActionScript 3.0 to 2.0 for SWF Player 6).
pub fn set_player(x: &mut XmlDoc, i: usize) {
    let p = PLAYERS[i];
    set(x, SWF, "Version", &p.version.to_string());
    set(x, SWF, "ExternalPlayer", p.external);
    if !p.scripts.contains(&script(x)) {
        let s = *p
            .scripts
            .last()
            .expect("every player runs some ActionScript");
        set(x, SWF, "ActionScriptVersion", &s.to_string());
    }
}

/// Format `key`'s file name as the dialog shows it: the document's name with the format's extension
/// while it uses the default name, else the one set. `defaultNames` on overrides every format's own
/// name (a `flashFileName` with `defaultNames` 1 is published under the document's name).
pub fn file_name(x: &XmlDoc, stem: &str, format: &Format) -> String {
    let default = flag(x, FORMAT_GROUP, "defaultNames", true)
        || flag(x, FORMAT_GROUP, &format!("{}DefaultName", format.key), true);
    match get(x, FORMAT_GROUP, &format!("{}FileName", format.key)) {
        Some(name) if !default && !name.is_empty() => name,
        _ => format!("{stem}.{}", format.ext),
    }
}

/// Sets format `key`'s file name: its default name is off from then on, unless the name is
/// emptied.
pub fn set_file_name(x: &mut XmlDoc, format: &Format, name: &str) {
    let name = name.trim();
    set(x, FORMAT_GROUP, &format!("{}FileName", format.key), name);
    set_flag(
        x,
        FORMAT_GROUP,
        &format!("{}DefaultName", format.key),
        name.is_empty(),
    );
    if !name.is_empty() {
        set_flag(x, FORMAT_GROUP, "defaultNames", false);
    }
}

/// File ▸ Publish Settings ▸ the profile menu: a new profile `name` with legacy 5.5's defaults
/// (`copy` false) or a copy of the current one, made current.
pub fn add_profile(x: &mut XmlDoc, name: &str, copy: bool, stem: &str) {
    let src = if copy {
        profiles_of(x).nth(current(x)).cloned()
    } else {
        None
    };
    let mut p = src.unwrap_or_else(|| {
        new_document(stem)
            .root
            .child("flash_profile")
            .cloned()
            .expect("the template has a profile")
    });
    p.set_attr("name", name);
    x.root.children.push(Node::Element(p));
    let n = profiles_of(x).count();
    select_profile(x, n - 1);
}

/// Makes profile `i` the current one.
pub fn select_profile(x: &mut XmlDoc, i: usize) {
    let n = profiles_of(x).count();
    for j in 0..n {
        if let Some(p) = profile_mut(x, j) {
            p.set_attr("current", if j == i { "true" } else { "false" });
        }
    }
}

pub fn rename_profile(x: &mut XmlDoc, name: &str) {
    let i = current(x);
    if let Some(p) = profile_mut(x, i) {
        p.set_attr("name", name);
    }
}

/// Deletes the current profile (never the last one); the first becomes current.
pub fn delete_profile(x: &mut XmlDoc) -> bool {
    if profiles_of(x).count() < 2 {
        return false;
    }
    let i = current(x);
    let mut seen = 0;
    let at = x.root.children.iter().position(|n| {
        let hit = matches!(n, Node::Element(e) if e.name == "flash_profile");
        if hit {
            seen += 1;
        }
        hit && seen == i + 1
    });
    if let Some(at) = at {
        x.root.children.remove(at);
    }
    select_profile(x, 0);
    true
}

/// A publish profile as JSFL `exportPublishProfileString` gives it (profile `name`, else the
/// current one): the `<flash_profile>` element alone, without `current`, two-space indents
/// and LF line ends.
pub fn profile_string(x: &XmlDoc, name: Option<&str>) -> Option<String> {
    let all: Vec<&Element> = profiles_of(x).collect();
    let p = match name {
        Some(n) => *all.iter().find(|e| e.attr("name") == Some(n))?,
        None => *all
            .iter()
            .find(|e| e.attr("current") == Some("true"))
            .or(all.first())?,
    };
    let mut root = p.clone();
    root.attrs.retain(|(k, _)| k != "current");
    root.source_attrs.retain(|(k, _, _)| k != "current");
    let doc = XmlDoc {
        root,
        style: ide_xfl::xml::XmlStyle {
            bom: false,
            prolog: String::new(),
            indent: "  ".into(),
            depth_indent: Vec::new(),
            newline: "\n".into(),
            epilog: "\n".into(),
            ..x.style.clone()
        },
    };
    String::from_utf8(doc.to_bytes()).ok()
}

/// A profile file as legacy 5.5's Export profile… and JSFL `exportPublishProfile` write it: a UTF-8
/// BOM, `<?xml version="1.0"?>`, then [`profile_string`] (the two files were byte-identical).
pub fn profile_file(x: &XmlDoc, name: Option<&str>) -> Option<Vec<u8>> {
    let mut out = b"\xEF\xBB\xBF<?xml version=\"1.0\"?>\n".to_vec();
    out.extend_from_slice(profile_string(x, name)?.as_bytes());
    Some(out)
}

/// The `<flash_profile>` in `text` (a profile file or string), without `current`.
fn parse_profile(text: &[u8]) -> Option<Element> {
    let d = ide_xfl::xml::parse_document(text).ok()?;
    if d.root.name != "flash_profile" {
        return None;
    }
    let mut p = d.root;
    p.attrs.retain(|(k, _)| k != "current");
    p.source_attrs.retain(|(k, _, _)| k != "current");
    Some(p)
}

/// The name of the profile in `text`, if it is one ("Imported" when it has none).
pub fn profile_name(text: &[u8]) -> Option<String> {
    parse_profile(text).map(|p| p.attr("name").unwrap_or("Imported").to_owned())
}

/// Import profile… and JSFL `importPublishProfileString`: the profile in `text` added, or in
/// place of the profile of its name, and made current. Its index, or `None` if `text` isn't a
/// profile.
pub fn import_profile(x: &mut XmlDoc, text: &[u8]) -> Option<usize> {
    let p = parse_profile(text)?;
    let name = p.attr("name").unwrap_or("Imported").to_owned();
    let at = x.root.children.iter().position(|n| {
        matches!(n, Node::Element(e)
            if e.name == "flash_profile" && e.attr("name") == Some(name.as_str()))
    });
    match at {
        Some(at) => x.root.children[at] = Node::Element(p),
        None => x.root.children.push(Node::Element(p)),
    }
    let i = profiles(x).iter().position(|n| *n == name).unwrap_or(0);
    select_profile(x, i);
    Some(i)
}

/// `;`-separated class path entries (AS2 `PackagePaths`, AS3 `AS3PackagePaths`).
pub fn paths(x: &XmlDoc, key: &str) -> Vec<String> {
    get_or(x, SWF, key, "")
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn set_paths(x: &mut XmlDoc, key: &str, paths: &[String]) {
    let v: Vec<&str> = paths
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    set(x, SWF, key, &v.join(";"));
}

/// The AS3 compiler switches legacy 5.5 keeps both on their own and summed in `AS3Flags`.
pub const AS3_STRICT: (&str, u32) = ("AS3Strict", 2);
pub const AS3_WARNINGS: (&str, u32) = ("AS3Coach", 4);
pub const AS3_AUTO_DECLARE: (&str, u32) = ("AS3AutoDeclare", 4096);

pub fn as3_switch(x: &XmlDoc, s: (&str, u32)) -> bool {
    get(x, SWF, s.0).is_some_and(|v| v.trim() != "0" && !v.trim().is_empty())
}

pub fn set_as3_switch(x: &mut XmlDoc, s: (&str, u32), on: bool) {
    set(x, SWF, s.0, if on { &s.1 } else { &0 }.to_string().as_str());
    let flags: u32 = get(x, SWF, "AS3Flags")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    let flags = if on { flags | s.1 } else { flags & !s.1 };
    set(x, SWF, "AS3Flags", &flags.to_string());
}

/// The AS3 library path's SWC entries: those linked `external` (the external library path)
/// or the others (the library path), as `document.libraryPath` /
/// `externalLibraryPath` list them.
pub fn library_paths(x: &XmlDoc, external: bool) -> Vec<String> {
    let Some(lp) = profiles_of(x)
        .nth(current(x))
        .and_then(|p| p.child(SWF))
        .and_then(|f| f.child("LibraryPath"))
    else {
        return Vec::new();
    };
    lp.children_named("library-path-entry")
        .filter(|e| {
            (e.child("linkage")
                .map(|l| l.text().trim().to_owned())
                .as_deref()
                == Some("external"))
                == external
        })
        .filter_map(|e| e.child("swc-path").map(|p| p.text().trim().to_owned()))
        .collect()
}

/// Sets the library path (`external` false: entries linked `merge`) or the external library path,
/// keeping the other kind's entries (setting `libraryPath` dropped legacy 5.5's default entries,
/// `externalLibraryPath` added after them).
pub fn set_library_paths(x: &mut XmlDoc, external: bool, paths: &[String]) {
    let i = current(x);
    let Some(p) = profile_mut(x, i) else { return };
    let lp = child_mut(child_mut(p, SWF), "LibraryPath");
    let is_external = |n: &Node| match n {
        Node::Element(e) if e.name == "library-path-entry" => {
            e.child("linkage")
                .map(|l| l.text().trim().to_owned())
                .as_deref()
                == Some("external")
        }
        _ => false,
    };
    let is_entry = |n: &Node| matches!(n, Node::Element(e) if e.name == "library-path-entry");
    lp.children
        .retain(|n| !is_entry(n) || is_external(n) != external);
    let new: Vec<Node> = paths
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| library_path_entry(p, external))
        .collect();
    if external {
        lp.children.extend(new);
    } else {
        // Before the external entries.
        let at = lp
            .children
            .iter()
            .position(is_entry)
            .unwrap_or(lp.children.len());
        for (k, n) in new.into_iter().enumerate() {
            lp.children.insert(at + k, n);
        }
    }
}

fn library_path_entry(path: &str, external: bool) -> Node {
    let text = |name: &str, v: &str| {
        let mut c = Element::new(name);
        c.open_close = true;
        c.children.push(Node::Text(v.to_owned()));
        Node::Element(c)
    };
    let mut e = Element::new("library-path-entry");
    e.children.push(text("swc-path", path));
    e.children
        .push(text("linkage", if external { "external" } else { "merge" }));
    Node::Element(e)
}

/// Adds a SWC to the end of the library path, the entries there left as they are; not a second
/// time.
pub fn add_library_path(x: &mut XmlDoc, path: &str) {
    if [false, true]
        .iter()
        .any(|&e| library_paths(x, e).iter().any(|p| p == path))
    {
        return;
    }
    let i = current(x);
    let Some(p) = profile_mut(x, i) else { return };
    let lp = child_mut(child_mut(p, SWF), "LibraryPath");
    let last = (lp.children.iter())
        .rposition(|n| matches!(n, Node::Element(e) if e.name == "library-path-entry"));
    let at = last.map_or(lp.children.len(), |i| i + 1);
    lp.children.insert(at, library_path_entry(path, false));
}

/// A library path entry's linkage (`<linkage>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Linkage {
    Merge,
    External,
    Rsl,
}

impl Linkage {
    /// Its value in the file.
    pub fn value(self) -> &'static str {
        match self {
            Linkage::Merge => "merge",
            Linkage::External => "external",
            Linkage::Rsl => "rsl",
        }
    }

    pub fn of(v: &str) -> Self {
        match v.trim() {
            "rsl" => Linkage::Rsl,
            "external" => Linkage::External,
            _ => Linkage::Merge,
        }
    }

    /// How the Library path tree names it ("Link Type: …").
    pub fn label(self) -> &'static str {
        match self {
            Linkage::Merge => "Merged into code",
            Linkage::External => "External",
            Linkage::Rsl => "Runtime shared library",
        }
    }

    /// Its name in the Link Type and Default linkage menus.
    pub fn menu_label(self) -> &'static str {
        match self {
            Linkage::Rsl => "Runtime shared library (RSL)",
            _ => self.label(),
        }
    }
}

/// An AS3 library path entry (`<library-path-entry>`): a SWC or a folder of SWCs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    pub path: String,
    pub linkage: Linkage,
    /// `usesDefault="true"`: linked as `DefaultLibraryLinkage` says.
    pub uses_default: bool,
    /// The RSL deployment paths: each `<rsl-url>` and the `<policy-file-url>` after it (empty when
    /// none). Kept when the linkage isn't RSL, as legacy 5.5 keeps them.
    pub urls: Vec<(String, String)>,
}

impl LibraryEntry {
    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            linkage: Linkage::Merge,
            uses_default: false,
            urls: Vec::new(),
        }
    }

    pub fn is_swc(&self) -> bool {
        self.path.to_ascii_lowercase().ends_with(".swc")
    }
}

/// A `<library-version>`: what a known SWC (legacy 5.5's textLayout.swc) defaults to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryVersion {
    pub path: String,
    /// `<feature name>`, e.g. `tlfText`.
    pub feature: Option<String>,
    pub urls: Vec<(String, String)>,
}

/// A feature's name as the Library path tree shows it ("Feature: TLF Text").
pub fn feature_label(name: &str) -> &str {
    match name {
        "tlfText" => "TLF Text",
        _ => name,
    }
}

fn swf_child<'a>(x: &'a XmlDoc, name: &str) -> Option<&'a Element> {
    profiles_of(x).nth(current(x))?.child(SWF)?.child(name)
}

/// Each `rsl-url` with the `policy-file-url` that follows it.
fn url_pairs(e: &Element) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for c in e.elements() {
        let v = c.text().trim().to_owned();
        match c.name.as_str() {
            "rsl-url" => out.push((v, String::new())),
            "policy-file-url" => {
                if let Some(last) = out.last_mut() {
                    last.1 = v;
                }
            }
            _ => {}
        }
    }
    out
}

/// `DefaultLibraryLinkage` (RSL when missing).
pub fn default_linkage(x: &XmlDoc) -> Linkage {
    get(x, SWF, "DefaultLibraryLinkage").map_or(Linkage::Rsl, |v| Linkage::of(&v))
}

/// The AS3 library path, in order.
pub fn library_entries(x: &XmlDoc) -> Vec<LibraryEntry> {
    let Some(lp) = swf_child(x, "LibraryPath") else {
        return Vec::new();
    };
    lp.children_named("library-path-entry")
        .map(|e| {
            let l = e.child("linkage");
            LibraryEntry {
                path: e
                    .child("swc-path")
                    .map(|p| p.text().trim().to_owned())
                    .unwrap_or_default(),
                linkage: Linkage::of(&l.map(|l| l.text()).unwrap_or_default()),
                uses_default: l.is_some_and(|l| l.attr("usesDefault") == Some("true")),
                urls: url_pairs(e),
            }
        })
        .collect()
}

/// The library versions (`<LibraryVersions>`).
pub fn library_versions(x: &XmlDoc) -> Vec<LibraryVersion> {
    let Some(lv) = swf_child(x, "LibraryVersions") else {
        return Vec::new();
    };
    lv.children_named("library-version")
        .map(|e| LibraryVersion {
            path: e
                .child("swc-path")
                .map(|p| p.text().trim().to_owned())
                .unwrap_or_default(),
            feature: e
                .child("feature")
                .and_then(|f| f.attr("name"))
                .map(str::to_owned),
            urls: url_pairs(e),
        })
        .collect()
}

/// The library version of `path`, if it has one (then "Use default shared library linkage"
/// can be ticked and Reset to defaults restores its URLs).
pub fn library_version(x: &XmlDoc, path: &str) -> Option<LibraryVersion> {
    library_versions(x).into_iter().find(|v| v.path == path)
}

/// Writes the library path as legacy 5.5's dialog does: `swc-path`, `linkage` (`usesDefault="true"`
/// with the default's value), then each URL and its policy file URL.
pub fn set_library_entries(x: &mut XmlDoc, entries: &[LibraryEntry]) {
    let default = default_linkage(x);
    let i = current(x);
    let Some(p) = profile_mut(x, i) else { return };
    let lp = child_mut(child_mut(p, SWF), "LibraryPath");
    let text = |name: &str, v: &str| {
        let mut c = Element::new(name);
        c.open_close = true;
        if !v.is_empty() {
            c.children.push(Node::Text(v.to_owned()));
        }
        c
    };
    let at = lp
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(e) if e.name == "library-path-entry"))
        .unwrap_or(lp.children.len());
    lp.children
        .retain(|n| !matches!(n, Node::Element(e) if e.name == "library-path-entry"));
    let new = entries.iter().map(|en| {
        let mut e = Element::new("library-path-entry");
        e.children.push(Node::Element(text("swc-path", &en.path)));
        let mut l = text(
            "linkage",
            if en.uses_default { default } else { en.linkage }.value(),
        );
        if en.uses_default {
            l.set_attr("usesDefault", "true");
        }
        e.children.push(Node::Element(l));
        for (url, policy) in &en.urls {
            e.children.push(Node::Element(text("rsl-url", url)));
            if !policy.is_empty() {
                e.children
                    .push(Node::Element(text("policy-file-url", policy)));
            }
        }
        Node::Element(e)
    });
    let at = at.min(lp.children.len());
    let tail = lp.children.split_off(at);
    lp.children.extend(new);
    lp.children.extend(tail);
}

/// AS3 config constants: `NAME="value";` pairs.
pub fn config_constants(x: &XmlDoc) -> Vec<(String, String)> {
    get_or(x, SWF, "AS3ConfigConst", "")
        .split(';')
        .filter_map(|c| {
            let (n, v) = c.split_once('=')?;
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(v);
            Some((n.trim().to_owned(), v.to_owned()))
        })
        .collect()
}

pub fn set_config_constants(x: &mut XmlDoc, c: &[(String, String)]) {
    let mut s = String::new();
    for (n, v) in c {
        if !n.trim().is_empty() {
            s += &format!("{}=\"{}\";", n.trim(), v);
        }
    }
    set(x, SWF, "AS3ConfigConst", &s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_and_script() {
        let mut x = new_document("a");
        // The SWF Player 6 can't run ActionScript 3.0: legacy 5.5 switches to 2.0.
        set_player(&mut x, 1);
        assert_eq!(get(&x, SWF, "Version").as_deref(), Some("6"));
        assert_eq!(get(&x, SWF, "ExternalPlayer").as_deref(), Some(""));
        assert_eq!(script(&x), 2);
        let android = PLAYERS.iter().position(|p| p.external == "android_0");
        set_player(&mut x, android.unwrap());
        assert_eq!(get(&x, SWF, "ExternalPlayer").as_deref(), Some("android_0"));
        assert_eq!(script(&x), 3);
        assert_eq!(player(&x), android);
    }

    #[test]
    fn profiles_add_rename_delete() {
        let mut x = new_document("a");
        set_player(&mut x, 3);
        add_profile(&mut x, "Copy", true, "a");
        assert_eq!(profiles(&x), ["Default", "Copy"]);
        assert_eq!(current(&x), 1);
        assert_eq!(player(&x), Some(3));
        add_profile(&mut x, "Fresh", false, "a");
        assert_eq!(player(&x), Some(6));
        rename_profile(&mut x, "Mine");
        assert_eq!(profiles(&x), ["Default", "Copy", "Mine"]);
        assert!(delete_profile(&mut x));
        assert_eq!(profiles(&x), ["Default", "Copy"]);
        assert_eq!(current(&x), 0);
        let back = ide_xfl::xml::parse_document(&x.to_bytes()).unwrap();
        assert_eq!(profiles(&back), ["Default", "Copy"]);
    }
}

#[cfg(test)]
mod feature_tests {
    use super::*;

    /// The players after legacy 5.5's are chosen and read back; other combinations aren't taken for
    /// them.
    #[test]
    fn later_players() {
        let mut x = new_document("a");
        for (i, p) in PLAYERS.iter().enumerate() {
            set_player(&mut x, i);
            assert_eq!(player(&x), Some(i), "{}", p.label);
            assert!(p.scripts.contains(&script(&x)), "{}", p.label);
        }
        let mut of = |version: &str, external: &str| {
            set(&mut x, SWF, "Version", version);
            set(&mut x, SWF, "ExternalPlayer", external);
            player(&x).map(|i| PLAYERS[i].label)
        };
        assert_eq!(of("15", "FlashPlayer11.2"), Some("SWF Player 11.2"));
        assert_eq!(of("13", "FlashPlayer11"), Some("SWF Player 11.0"));
        assert_eq!(of("10", "FlashPlayer10.1"), Some("SWF Player 10 & 10.1"));
        assert_eq!(of("9", ""), Some("SWF Player 9"));
        for (v, e) in [
            ("15", "android_0"),
            ("10", "FlashPlayer11.2"),
            ("43", "FlashPlayer32.0"),
        ] {
            assert_eq!(of(v, e), None, "{v} {e}");
        }
    }

    /// What each target player offers, and the alert.
    #[test]
    fn features_by_player_as_legacy() {
        let mut x = new_document("a");
        let at = |x: &mut XmlDoc, label: &str| {
            let i = PLAYERS.iter().position(|p| p.label == label).unwrap();
            set_player(x, i);
        };
        assert!(supports(Some(&x), Feature::Visible));
        at(&mut x, "SWF Player 10 & 10.1");
        assert!(!supports(Some(&x), Feature::Visible));
        assert!(supports(Some(&x), Feature::Filters));
        at(&mut x, "SWF Player 8");
        assert!(supports(Some(&x), Feature::CacheAsBitmap));
        at(&mut x, "SWF Player 7");
        for f in [
            Feature::Filters,
            Feature::Blending,
            Feature::CacheAsBitmap,
            Feature::ReadableText,
        ] {
            assert!(!supports(Some(&x), f));
        }
        assert_eq!(
            unsupported_text(Some(&x), Feature::CacheAsBitmap),
            "This feature is not supported by SWF Player 7 . To use this feature, you \
             must target SWF Player 8."
        );
        assert!(supports(None, Feature::Visible));
    }
}
