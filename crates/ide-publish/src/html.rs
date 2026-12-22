//! File ▸ Publish's HTML page, as legacy 5.5 writes it.
//!
//! The page is one of legacy 5.5's HTML templates (`HTML/*.html` in legacy 5.5's configuration
//! folder, read from SplashCraft's settings folder) with its `$TT`…`$DF` header taken off, its
//! `$XX` variables filled in, every empty line dropped, and a UTF-8 BOM in front.
//! A template with a `$DX` detection file uses `Detection/<that file>` instead when
//! Publish Settings ▸ HTML's player version detection is on, and its `$DJ` script
//! (`swfobject.js`) is copied beside the page.
//!
//! The variables:
//! - `$TI` the SWF's name without `.swf` (`id`, title); `$MO` the SWF's path without `.swf`.
//! - `$WI`/`$HE` the size (the document's, the pixels set, or `NN%`); `$BG` the background.
//! - `$QU` `$PL` `$LO` `$WM` `$SC` `$ME` `$DE` `$SA` `$HA`: the playback settings.
//! - `$FV.$JR.$NR`: the SWF version and `0.0`; with detection, the player version
//!   `Detection/PlayerVersions.xml` gives for it (SWF 11 → `10.2.153`, 8 → `8.0.24`).
//! - `$PO` / `$PE`: `<param>`s and `<embed>` attributes for the settings that differ from the
//!   player's defaults (the movie, quality and background always).
//! - `$MT` the movie's static text as HTML, `$MU` its buttons' `getURL` addresses, `$BL` the
//!   anchors (named frames of type anchor), in comments and links for search engines.
//! - `$IM` `$IS` `$IU` `$IW` `$IH`: the image map template's map, image, and size.
//! - `$CS` the charset `<meta>`; `$JS` the detection script's name.
//!
//! SplashCraft's own templates ([`BUILT_IN`], `templates/`) play the movie with Ruffle, as SWF
//! Player is no longer distributed. They are used when the settings folder has no template of the
//! name asked for (a missing template falls back to [`RUFFLE`]), and add Ruffle's spellings of the
//! settings:
//! - `$CW`/`$CH` the size as CSS (`550px`, `80%`).
//! - `$RQ` quality (`low`, `medium`, `high`, `best`), `$RS` scale (`showAll`, `noborder`,
//!   `exactfit`, `noscale`), `$RA` salign (`TL`…, empty for centred), `$RW` wmode, `$RP`
//!   autoplay (`on`, or `off` when paused at start), `$RU` the unmute overlay (`visible`
//!   with sounds in the library, else `hidden`).

use ide_model::{Document, PageElement, TimelineRef};

/// Publish Settings ▸ HTML, and the page's name.
#[derive(Debug, Clone, PartialEq)]
pub struct HtmlSettings {
    /// Formats ▸ HTML is ticked.
    pub enabled: bool,
    /// The page's file name (as set; `None` for the document's name).
    pub file: Option<String>,
    /// The template's file name (`Default.html` when none is set).
    pub template: String,
    pub detect: bool,
    /// Show warning message (`showTagWarnMsg`, on unless "0"): Publish warns about a
    /// template tag that needs a format that isn't ticked.
    pub warn: bool,
    /// 0 match movie, 1 pixels, 2 percent.
    pub units: u32,
    pub width: String,
    pub height: String,
    /// HTML alignment: 0 default, 1 left, 2 right, 3 top, 4 bottom.
    pub align: u32,
    pub looping: bool,
    pub paused: bool,
    /// 0 show all, 1 no border, 2 exact fit, 3 no scale.
    pub scale: u32,
    /// SWF alignment: 0 left/top, 1 centre, 2 right/bottom.
    pub h_align: u32,
    pub v_align: u32,
    /// 0 low, 1 auto low, 2 auto high, 3 medium, 4 high, 5 best.
    pub quality: u32,
    /// 0 window, 1 opaque windowless, 2 transparent windowless.
    pub window_mode: u32,
    pub menu: bool,
    pub device_font: bool,
    /// The image formats ticked (GIF, JPEG, PNG), for the image map template.
    pub images: [bool; 3],
}

impl Default for HtmlSettings {
    fn default() -> Self {
        HtmlSettings {
            enabled: true,
            file: None,
            template: String::new(),
            detect: false,
            warn: true,
            units: 0,
            width: "550".into(),
            height: "400".into(),
            align: 0,
            looping: true,
            paused: false,
            scale: 0,
            h_align: 1,
            v_align: 1,
            quality: 4,
            window_mode: 0,
            menu: true,
            device_font: false,
            images: [false; 3],
        }
    }
}

impl HtmlSettings {
    pub fn of(doc: &Document) -> HtmlSettings {
        let mut s = HtmlSettings::default();
        let (mut default_names, mut default_name, mut file) = (true, true, String::new());
        let Some(x) = &doc.publish_settings else {
            return s;
        };
        x.root.walk(&mut |e| {
            let t = e.text();
            let t = t.trim();
            let n = |d: u32| t.parse().unwrap_or(d);
            match e.name.as_str() {
                "PublishFormatProperties" => {}
                "html" => s.enabled = t != "0",
                "gif" => s.images[0] = t == "1",
                "jpeg" => s.images[1] = t == "1",
                "png" => s.images[2] = t == "1",
                "defaultNames" => default_names = t != "0",
                "htmlDefaultName" => default_name = t != "0",
                "htmlFileName" => file = t.to_owned(),
                _ => {}
            }
            if e.name != "PublishHtmlProperties" {
                return;
            }
            for c in e.children.iter() {
                let ide_xfl::xml::Node::Element(c) = c else {
                    continue;
                };
                let t = c.text();
                let t = t.trim();
                let n = |d: u32| t.parse().unwrap_or(d);
                match c.name.as_str() {
                    "VersionDetectionIfAvailable" => s.detect = t == "1",
                    "showTagWarnMsg" => s.warn = t != "0",
                    "Width" => s.width = t.to_owned(),
                    "Height" => s.height = t.to_owned(),
                    "Align" => s.align = n(0),
                    "Units" => s.units = n(0),
                    "Loop" => s.looping = t != "0",
                    "StartPaused" => s.paused = t == "1",
                    "Scale" => s.scale = n(0),
                    "HorizontalAlignment" => s.h_align = n(1),
                    "VerticalAlignment" => s.v_align = n(1),
                    "Quality" => s.quality = n(4),
                    "WindowMode" => s.window_mode = n(0),
                    "DisplayMenu" => s.menu = t != "0",
                    "DeviceFont" => s.device_font = t == "1",
                    "TemplateFileName" => {
                        // A full path into whoever saved it's own HTML folder: its name.
                        s.template = t.rsplit(['/', '\\']).next().unwrap_or("").to_owned()
                    }
                    _ => {}
                }
            }
            let _ = n;
        });
        if !default_names && !default_name && !file.is_empty() {
            s.file = Some(file);
        }
        s
    }

    /// Where File ▸ Publish writes the page of the document saved at `fla` (`None` when the HTML
    /// format is off). Legacy 5.5 adds `.html` to a name without it (`page.htm` → `page.htm.html`).
    pub fn path(&self, fla: &std::path::Path) -> Option<std::path::PathBuf> {
        if !self.enabled {
            return None;
        }
        let dir = fla.parent().unwrap_or(std::path::Path::new(""));
        let name = match &self.file {
            Some(n) => n.replace('\\', "/"),
            None => {
                let stem = fla.file_stem().unwrap_or_default().to_string_lossy();
                format!("{stem}.html")
            }
        };
        let name = if name.to_ascii_lowercase().ends_with(".html") {
            name
        } else {
            format!("{name}.html")
        };
        Some(dir.join(name))
    }
}

/// SplashCraft's own HTML templates: file name and text.
pub const BUILT_IN: [(&str, &str); 4] = [
    (RUFFLE, include_str!("../templates/Ruffle.html")),
    (
        "Ruffle Full Window.html",
        include_str!("../templates/Ruffle Full Window.html"),
    ),
    (
        "Ruffle Self-hosted.html",
        include_str!("../templates/Ruffle Self-hosted.html"),
    ),
    (
        "Ruffle Object Markup.html",
        include_str!("../templates/Ruffle Object Markup.html"),
    ),
];

/// Earlier names of built-in templates, which documents may still name: (old, current).
const RENAMED: [(&str, &str); 1] = [("Ruffle Flash Markup.html", "Ruffle Object Markup.html")];

/// The template a page falls back to when the one asked for isn't in the settings folder.
pub const RUFFLE: &str = "Ruffle.html";

/// The built-in template of this file name.
pub fn built_in(name: &str) -> Option<&'static str> {
    let name = RENAMED
        .iter()
        .find(|(old, _)| *old == name)
        .map_or(name, |(_, new)| new);
    BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

/// A published page and the files that go beside it (`swfobject.js`).
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub html: Vec<u8>,
    pub extra: Vec<(String, Vec<u8>)>,
    /// The template has an image tag (`$IS`, `$IM`): it needs an image format ticked.
    pub uses_image: bool,
}

/// Legacy 5.5's warning when the template needs a format that isn't ticked, shown unless Show
/// warning message is off.
pub const TAG_WARNING: &str = "The HTML template for this document contains a tag which \
    requires additional formats to be selected and published. Publish will proceed without \
    creating this file. Publish will write the corresponding filename to the destination HTML \
    file.";

/// The template's header (`$TT` title, `$DX` detection template, `$DJ` its script) and body.
struct Template {
    detection: Option<String>,
    script: Option<String>,
    body: String,
}

fn template(text: &str) -> Template {
    let text = text.trim_start_matches('\u{feff}');
    let mut t = Template {
        detection: None,
        script: None,
        body: text.to_owned(),
    };
    if let Some(i) = text.find("$DF") {
        for l in text[..i].lines() {
            if let Some(v) = l.strip_prefix("$DX") {
                t.detection = Some(v.trim().to_owned()).filter(|v| !v.is_empty());
            }
            if let Some(v) = l.strip_prefix("$DJ") {
                t.script = Some(v.trim().to_owned()).filter(|v| !v.is_empty());
            }
        }
        t.body = text[i + 3..].trim_start_matches(['\r', '\n']).to_owned();
    }
    t
}

/// A template's title (`$TT`, as Publish Settings lists it) and whether it has a version
/// detection form (`$DX`).
pub fn template_info(text: &str) -> (String, bool) {
    let text = text.trim_start_matches('\u{feff}');
    let title = text
        .lines()
        .find_map(|l| l.strip_prefix("$TT"))
        .unwrap_or("")
        .trim()
        .to_owned();
    (title, template(text).detection.is_some())
}

/// A template's description: its lines between `$DS` and `$DF` (Publish Settings ▸
/// Info...).
pub fn template_description(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}');
    let (Some(a), Some(b)) = (text.find("$DS"), text.find("$DF")) else {
        return String::new();
    };
    if b < a {
        return String::new();
    }
    text[a + 3..b]
        .trim()
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

/// The player version asked for SWF version `v` when `PlayerVersions.xml` isn't used or lacks it.
/// From SWF 12 on the two differ (SWF 12 is player 10.3, 13 to 22 are 11.0 to 11.9), and legacy 5.5
/// has no such player; up to 11 it writes the SWF version.
fn default_player(v: u8) -> (u32, u32, u32) {
    match u32::from(v) {
        12 => (10, 3, 0),
        v @ 13..=22 => (11, v - 13, 0),
        v => (v, 0, 0),
    }
}

/// The player version `PlayerVersions.xml` lists for SWF version `v`: (major, minor, revision); SWF
/// 11 is SWF Player 10.2.
fn player_version(xml: &str, v: u8) -> Option<(u32, u32, u32)> {
    let doc = ide_xfl::xml::parse(xml.as_bytes()).ok()?;
    let root = if doc.name == "flash_player_info" {
        &doc
    } else {
        doc.child("flash_player_info")?
    };
    for c in root.children.iter() {
        let ide_xfl::xml::Node::Element(e) = c else {
            continue;
        };
        if e.name != "version" {
            continue;
        }
        let own: String = e
            .children
            .iter()
            .filter_map(|n| match n {
                ide_xfl::xml::Node::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        if own.trim().parse::<u8>().ok() != Some(v) {
            continue;
        }
        let num = |k: &str| e.child(k).and_then(|c| c.text().trim().parse::<u32>().ok());
        return Some((
            num("player_revision").unwrap_or(v as u32),
            num("major_revision").unwrap_or(0),
            num("minor_revision").unwrap_or(0),
        ));
    }
    None
}

/// What the page says about the movie: its text fields, its buttons' addresses, anchors and image
/// map areas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MovieFacts {
    /// The movie's text fields' contents, as in its DefineEditText tags: dynamic and input
    /// text, and static text published as a field.
    pub text: Vec<String>,
    /// The addresses of `getURL`s that begin a handler of a button on the main timeline.
    pub urls: Vec<String>,
    /// Anchor frame names on the main timeline.
    pub anchors: Vec<String>,
    /// Buttons on the image's frame with a `getURL`, from the top: pixel bounds, the first
    /// one's address and window.
    pub areas: Vec<([i64; 4], String, Option<String>)>,
}

/// The addresses and windows of a script's plain `getURL`s: those with literal arguments and no
/// method (with `"GET"` or `"POST"` the movie has another action, which legacy 5.5 doesn't read),
/// each with whether it begins its handler.
fn get_urls(script: &str) -> Vec<(String, Option<String>, bool)> {
    let script = without_comments(script);
    let mut out = Vec::new();
    for (i, m) in script.match_indices("getURL") {
        let lit = |s: &str| -> Option<(String, usize)> {
            let s2 = s.trim_start();
            let q = s2.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let end = s2[1..].find(q)?;
            Some((s2[1..1 + end].to_owned(), s.len() - s2.len() + end + 2))
        };
        let Some(r) = script[i + m.len()..].trim_start().strip_prefix('(') else {
            continue;
        };
        let Some((url, n)) = lit(r) else {
            continue;
        };
        let mut after = r[n..].trim_start();
        let mut target = None;
        if let Some(a) = after.strip_prefix(',') {
            let Some((t, n)) = lit(a) else {
                continue;
            };
            target = Some(t).filter(|t| !t.is_empty());
            after = a[n..].trim_start();
        }
        if !after.starts_with(')') {
            continue;
        }
        // The handler's first statement: nothing but `on (…) {` since the last handler.
        let before = script[..i].trim_end();
        let first = before.strip_suffix('{').is_some_and(|b| {
            b.trim_end()
                .strip_suffix(')')
                .and_then(|b| b.rfind('(').map(|k| b[..k].trim_end()))
                .is_some_and(|b| {
                    b.strip_suffix("on")
                        .is_some_and(|b| !b.ends_with(|c: char| c.is_alphanumeric() || c == '_'))
                })
        });
        out.push((url, target, first));
    }
    out
}

/// A script with its comments blanked out, strings kept.
fn without_comments(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let mut it = script.chars().peekable();
    let mut quote = None;
    while let Some(c) = it.next() {
        match (quote, c) {
            (Some(_), '\\') => {
                out.push(c);
                out.extend(it.next());
                continue;
            }
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '/') if it.peek() == Some(&'/') => {
                while it.next_if(|c| !matches!(c, '\r' | '\n')).is_some() {}
                continue;
            }
            (None, '/') if it.peek() == Some(&'*') => {
                it.next();
                let mut star = false;
                for c in it.by_ref() {
                    if star && c == '/' {
                        break;
                    }
                    star = c == '*';
                }
                out.push(' ');
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

fn number(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// The elements a timeline places at frame `at`, from the bottom: its layers from the last,
/// groups opened (with their matrices).
fn placed(t: &ide_model::Timeline, at: u32) -> Vec<&PageElement> {
    fn open<'a>(e: &'a PageElement, out: &mut Vec<&'a PageElement>) {
        match e {
            PageElement::Group(g) => {
                for m in g.members.iter().flat_map(|x| x.iter()) {
                    open(m, out);
                }
            }
            e => out.push(e),
        }
    }
    let mut out = Vec::new();
    let layers: Vec<_> = t.layers.iter().flat_map(|l| l.iter()).collect();
    for l in layers.into_iter().rev() {
        for f in l.frames.iter().flat_map(|f| f.iter()) {
            let start = f.index.unwrap_or(0);
            if start <= at && at < start + f.duration.unwrap_or(1).max(1) {
                for e in f.elements.iter().flat_map(|x| x.iter()) {
                    open(e, &mut out);
                }
            }
        }
    }
    out
}

/// Walks the movie as its SWF defines it: each frame's elements from the bottom, a symbol's
/// own when it is first met.
struct Walk<'a> {
    doc: &'a Document,
    fonts: Option<&'a ide_render::fonts::FontDb>,
    seen: std::collections::HashSet<String>,
    out: MovieFacts,
}

impl<'a> Walk<'a> {
    fn symbol(&self, name: &str) -> Option<&'a ide_model::SymbolItem> {
        self.doc
            .symbols
            .values()
            .map(|s| &s.item)
            .find(|i| i.name.as_deref() == Some(name))
    }

    /// `main`: on the main timeline, where buttons' addresses count.
    fn timeline(&mut self, t: &'a ide_model::Timeline, main: bool) {
        // A frame's elements come with its keyframe.
        let mut done = std::collections::HashSet::new();
        for at in 0..t.frame_count().max(1) {
            for e in placed(t, at) {
                if !done.insert(std::ptr::from_ref(e)) {
                    continue;
                }
                match e {
                    PageElement::Text(x)
                        if x.kind != "DOMStaticText" || crate::text::static_as_field(x) =>
                    {
                        self.out
                            .text
                            .push(crate::text::field_html(self.fonts, x, true));
                    }
                    PageElement::SymbolInstance(i) => {
                        if main
                            && i.symbol_type.as_deref() == Some("button")
                            && let Some(s) = i.script()
                        {
                            for (u, _, first) in get_urls(&s) {
                                if first && !self.out.urls.contains(&u) {
                                    self.out.urls.push(u);
                                }
                            }
                        }
                        if let Some(name) = i.library_item_name.as_deref()
                            && self.seen.insert(name.to_owned())
                            && let Some(t) = self.symbol(name).and_then(|s| s.timeline())
                        {
                            self.timeline(t, false);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The buttons with a `getURL` placed at frame `at` of a timeline drawn through `m`, from
    /// the top, those in movie clips and graphics (their first frame) too.
    fn areas(
        &mut self,
        t: &'a ide_model::Timeline,
        at: u32,
        m: [f64; 6],
        depth: usize,
        out: &mut Vec<(String, [f64; 6], String, Option<String>)>,
    ) {
        for e in placed(t, at).into_iter().rev() {
            let PageElement::SymbolInstance(i) = e else {
                continue;
            };
            let Some(name) = i.library_item_name.as_deref() else {
                continue;
            };
            let own = i
                .matrix
                .as_ref()
                .and_then(|w| w.get())
                .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
            let m = compose(m, own);
            if i.symbol_type.as_deref() == Some("button") {
                let urls = i.script().map(|s| get_urls(&s)).unwrap_or_default();
                if let Some((u, target, _)) = urls.into_iter().next() {
                    out.push((name.to_owned(), m, u, target));
                }
            } else if depth < 32
                && let Some(t) = self.symbol(name).and_then(|s| s.timeline())
            {
                self.areas(t, 0, m, depth + 1, out);
            }
        }
    }
}

/// `b` drawn through `a`.
fn compose(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

/// The facts for the page: the text fields in the order the SWF defines them (symbols exported
/// but not placed last), main timeline buttons' addresses, anchors on the scenes, and the
/// image map's areas on its frame (the first scene's frame labelled `#Map`, else `#Static`,
/// else its last frame).
pub fn movie_facts(doc: &Document, fonts: Option<&ide_render::fonts::FontDb>) -> MovieFacts {
    let mut w = Walk {
        doc,
        fonts,
        seen: Default::default(),
        out: MovieFacts::default(),
    };
    for t in doc.scenes() {
        w.timeline(t, true);
    }
    for s in doc.symbols.values() {
        if s.item.linkage_export_for_as == Some(true)
            && let Some(name) = s.item.name.clone()
            && w.seen.insert(name)
            && let Some(t) = s.item.timeline()
        {
            w.timeline(t, false);
        }
    }
    for t in doc.scenes() {
        for l in t.layers.iter().flat_map(|x| x.iter()) {
            for f in l.frames.iter().flat_map(|x| x.iter()) {
                if f.label_type.as_deref() == Some("anchor")
                    && let Some(n) = f.name.clone().filter(|n| !n.is_empty())
                {
                    w.out.anchors.push(n);
                }
            }
        }
    }
    let mut buttons = Vec::new();
    if let Some(t) = doc.scenes().next() {
        let at = crate::images::labelled(t, "#Map")
            .or_else(|| crate::images::labelled(t, "#Static"))
            .unwrap_or_else(|| t.frame_count().max(1) - 1);
        w.areas(t, at, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, &mut buttons);
    }
    let mut facts = w.out;
    if !buttons.is_empty() {
        let mut r = ide_render::Renderer::new(std::sync::Arc::new(doc.clone()));
        for (sym, mx, url, target) in buttons {
            // Bounds with strokes (a 10 px stroke's half lies outside the path: legacy 5.5's
            // 15,15,85,65 for a 20,20,80,60 box).
            let Some(b) = r.timeline_bounds(&TimelineRef::Symbol(sym), 0, true) else {
                continue;
            };
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for (x, y) in [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])] {
                let (x, y) = (x / 20.0, y / 20.0);
                let (px, py) = (mx[0] * x + mx[2] * y + mx[4], mx[1] * x + mx[3] * y + mx[5]);
                x0 = x0.min(px);
                y0 = y0.min(py);
                x1 = x1.max(px);
                y1 = y1.max(py);
            }
            let px = |v: f64| v.round() as i64;
            facts
                .areas
                .push(([px(x0), px(y0), px(x1), px(y1)], url, target));
        }
    }
    facts
}

/// Everything `page` needs besides the document's settings.
#[allow(missing_debug_implementations)]
pub struct PageInput<'a> {
    /// The SWF's path relative to the page, `.swf` included (`movie.swf`).
    pub swf: &'a str,
    /// The image map's image (`movie.png`): the first image format ticked, else the GIF's name
    /// (legacy 5.5 writes it although it makes no GIF).
    pub image: Option<&'a str>,
    /// The SWF version.
    pub version: u8,
    pub facts: &'a MovieFacts,
    /// Reads a file of legacy 5.5's configuration folder (`HTML/Default.html`,
    /// `Detection/swfobject.js`).
    pub read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
}

fn on_off(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

/// The page legacy 5.5 publishes for `doc`. Errors when the template can't be read.
pub fn page(doc: &Document, h: &HtmlSettings, input: &PageInput) -> Result<Page, String> {
    let name = if h.template.is_empty() {
        "Default.html"
    } else {
        h.template.as_str()
    };
    let read_text = |p: &str| {
        (input.read)(p)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .ok_or_else(|| format!("The legacy HTML template {p} isn't in the settings folder."))
    };
    // The settings folder's template, else ours of that name, else ours with Ruffle.
    let text = read_text(&format!("HTML/{name}"))
        .ok()
        .or_else(|| built_in(name).map(str::to_owned))
        .unwrap_or_else(|| built_in(RUFFLE).unwrap_or_default().to_owned());
    let mut tpl = template(&text);
    let mut extra = Vec::new();
    let mut js = String::new();
    if h.detect
        && let Some(d) = tpl.detection.clone()
    {
        let script = tpl.script.clone();
        tpl = template(&read_text(&format!("Detection/{d}"))?);
        if let Some(s) = script {
            let bytes = (input.read)(&format!("Detection/{s}"))
                .ok_or_else(|| format!("The legacy Detection/{s} isn't in the settings folder."))?;
            extra.push((s.clone(), bytes));
            js = s;
        }
    }
    let uses_image = tpl.body.contains("$IS") || tpl.body.contains("$IM");
    let (fv, jr, nr) = if h.detect {
        read_text("Detection/PlayerVersions.xml")
            .ok()
            .and_then(|x| player_version(&x, input.version))
            .unwrap_or_else(|| default_player(input.version))
    } else {
        default_player(input.version)
    };
    let mo = input
        .swf
        .strip_suffix(".swf")
        .unwrap_or(input.swf)
        .to_owned();
    let ti = mo.rsplit('/').next().unwrap_or(&mo).to_owned();
    let (wi, he) = match h.units {
        1 => (h.width.clone(), h.height.clone()),
        2 => (format!("{}%", h.width), format!("{}%", h.height)),
        _ => (number(doc.dom.width()), number(doc.dom.height())),
    };
    let bg = doc.dom.background_color().to_ascii_lowercase();
    let qu = ["low", "autolow", "autohigh", "medium", "high", "best"]
        .get(h.quality as usize)
        .copied()
        .unwrap_or("high");
    let sc = ["showall", "noborder", "exactfit", "noscale"]
        .get(h.scale as usize)
        .copied()
        .unwrap_or("showall");
    let wm = ["window", "opaque", "transparent"]
        .get(h.window_mode as usize)
        .copied()
        .unwrap_or("window");
    let ha = ["middle", "left", "right", "top", "bottom"]
        .get(h.align as usize)
        .copied()
        .unwrap_or("middle");
    let sa = format!(
        "{}{}",
        ["l", "", "r"]
            .get(h.h_align as usize)
            .copied()
            .unwrap_or(""),
        ["t", "", "b"]
            .get(h.v_align as usize)
            .copied()
            .unwrap_or("")
    );
    // $PO / $PE: what differs from the player's defaults.
    let mut attrs: Vec<(&str, String)> = Vec::new();
    if h.paused {
        attrs.push(("play", "false".into()));
    }
    if !h.looping {
        attrs.push(("loop", "false".into()));
    }
    if !h.menu {
        attrs.push(("menu", "false".into()));
    }
    attrs.push(("quality", qu.into()));
    if h.scale != 0 {
        attrs.push(("scale", sc.into()));
    }
    if !sa.is_empty() {
        attrs.push(("salign", sa.clone()));
    }
    if h.window_mode != 0 {
        attrs.push(("wmode", wm.into()));
    }
    if h.device_font {
        attrs.push(("devicefont", "true".into()));
    }
    attrs.push(("bgcolor", bg.clone()));
    let mut po = format!("<param name=\"movie\" value=\"{mo}.swf\" />");
    let mut pe = format!("src=\"{mo}.swf\" ");
    for (k, v) in &attrs {
        po.push_str(&format!("<param name=\"{k}\" value=\"{v}\" />"));
        pe.push_str(&format!("{k}=\"{v}\" "));
    }
    // Ruffle's spellings (the built-in templates).
    let (cw, ch) = match h.units {
        2 => (wi.clone(), he.clone()),
        _ => (format!("{wi}px"), format!("{he}px")),
    };
    let rq = ["low", "low", "high", "medium", "high", "best"]
        .get(h.quality as usize)
        .copied()
        .unwrap_or("high");
    let rs = ["showAll", "noborder", "exactfit", "noscale"]
        .get(h.scale as usize)
        .copied()
        .unwrap_or("showAll");
    let ra = sa.to_ascii_uppercase();
    // Legacy 5.5's player plays at once: Ruffle's "on" plays (muted, with its unmute overlay, where
    // the browser blocks sound); "auto" would show a play button instead.
    let rp = if h.paused { "off" } else { "on" };
    // Ruffle's unmute overlay covers the movie while the browser blocks sound: only for a
    // movie with sounds (a sound or video item in the library).
    let has_sound = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .any(|m| matches!(m.kind.as_str(), "DOMSoundItem" | "DOMVideoItem"));
    let ru = if has_sound { "visible" } else { "hidden" };
    let f = input.facts;
    // The comments before $MU, $MT and $BL are the template's own.
    let mu = f
        .urls
        .iter()
        .map(|u| format!("<a href=\"{u}\"></a>"))
        .collect::<Vec<_>>()
        .join("\n");
    let mt = if f.text.is_empty() {
        String::new()
    } else {
        format!("<!--\n{}\n-->", f.text.join("\n"))
    };
    let bl = f
        .anchors
        .iter()
        .map(|a| format!("<a name=\"{a}\"></a>"))
        .collect::<Vec<_>>()
        .join("\n");
    let areas: String = f
        .areas
        .iter()
        .map(|(b, u, t)| {
            let target = t
                .as_ref()
                .map(|t| format!(" TARGET=\"{t}\""))
                .unwrap_or_default();
            format!(
                "<AREA COORDS=\"{},{},{},{}\" HREF=\"{u}\"{target}>\r",
                b[0], b[1], b[2], b[3]
            )
        })
        .collect();
    // Legacy 5.5 ends the map's lines with `\r`.
    let im = format!("<map name=\"{ti}\">\r{areas}</map>\r");
    let image = input.image.unwrap_or("");
    let vars: Vec<(&str, String)> = vec![
        ("TI", ti.clone()),
        ("MO", mo.clone()),
        ("WI", wi.clone()),
        ("HE", he.clone()),
        ("BG", bg.clone()),
        ("QU", qu.into()),
        ("PL", on_off(!h.paused).into()),
        ("LO", on_off(h.looping).into()),
        ("WM", wm.into()),
        ("SC", sc.into()),
        ("ME", on_off(h.menu).into()),
        ("DE", on_off(h.device_font).into()),
        ("SA", sa.clone()),
        ("HA", ha.into()),
        ("FV", fv.to_string()),
        ("JR", jr.to_string()),
        ("NR", nr.to_string()),
        ("PO", po),
        ("PE", pe),
        ("MU", mu),
        ("MT", mt),
        ("BL", bl),
        (
            "CS",
            "<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\" />".into(),
        ),
        ("JS", js),
        ("IM", im),
        ("IS", format!("\"{image}\"")),
        ("IU", format!("\"#{ti}\"")),
        ("IW", number(doc.dom.width())),
        ("IH", number(doc.dom.height())),
        ("CW", cw),
        ("CH", ch),
        ("RQ", rq.into()),
        ("RS", rs.into()),
        ("RA", ra),
        ("RW", wm.into()),
        ("RP", rp.into()),
        ("RU", ru.into()),
    ];
    let body = &tpl.body;
    let mut out = String::with_capacity(body.len() * 2);
    let mut i = 0;
    while let Some(d) = body[i..].find('$') {
        let at = i + d;
        out.push_str(&body[i..at]);
        let key = body.get(at + 1..at + 3).unwrap_or("");
        match vars.iter().find(|(k, _)| *k == key) {
            Some((k, v)) => {
                out.push_str(v);
                i = at + 3;
                // $PO and $IM take their line's end with them: `<param …/><embed …`,
                // `<map …></map><img …` on one line.
                if matches!(*k, "PO" | "IM") && body[i..].starts_with('\n') {
                    i += 1;
                }
            }
            None => {
                out.push('$');
                i = at + 1;
            }
        }
    }
    out.push_str(&body[i..]);
    // Every empty line goes.
    let mut html = String::from("\u{feff}");
    for l in out.split_inclusive('\n') {
        if l.trim_end_matches(['\r', '\n']).is_empty() {
            continue;
        }
        html.push_str(l);
    }
    Ok(Page {
        html: html.into_bytes(),
        extra,
        uses_image,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_in_scripts() {
        let get = |s: &str| -> Vec<(String, Option<String>, bool)> { get_urls(s) };
        assert_eq!(
            get("on (release) {\n\tgetURL(\"http://a/b\", \"_blank\");\n}"),
            [("http://a/b".into(), Some("_blank".into()), true)]
        );
        assert_eq!(
            get("getURL('x');getURL(v);getURL('a' + v);getURL('p', 'w', 'GET');"),
            [("x".into(), None, false)]
        );
        // First in its handler, comments apart.
        assert_eq!(
            get(
                "on (press, keyPress \"a\") {\n// getURL('n');\ngetURL('a//b');}\n\
                 on (release) { stop(); getURL('c'); }\non(release){if (q) {getURL('d');}}"
            ),
            [
                ("a//b".into(), None, true),
                ("c".into(), None, false),
                ("d".into(), None, false)
            ]
        );
    }

    #[test]
    fn player_versions() {
        let x = "<?xml version=\"1.0\"?>\n<flash_player_info version=\"1.0\">\n<version>11\n<player_revision>10</player_revision>\n<major_revision>2</major_revision>\n<minor_revision>153</minor_revision>\n</version>\n<version>8\n<major_revision>0</major_revision>\n<minor_revision>24</minor_revision>\n</version>\n</flash_player_info>";
        assert_eq!(player_version(x, 11), Some((10, 2, 153)));
        assert_eq!(player_version(x, 8), Some((8, 0, 24)));
        assert_eq!(player_version(x, 9), None);
        assert_eq!(default_player(11), (11, 0, 0));
        assert_eq!(default_player(12), (10, 3, 0));
        assert_eq!(default_player(15), (11, 2, 0));
        assert_eq!(default_player(22), (11, 9, 0));
    }

    #[test]
    fn template_titles() {
        let t =
            "\u{feff}$TTSWF Only\n$DXDefaultDetection.html\n$DJswfobject.js\n$DS\nx\n$DF\n\n<html>";
        assert_eq!(template_info(t), ("SWF Only".into(), true));
        assert_eq!(
            template_info("$TTImage Map\n$DS\n$DF\n"),
            ("Image Map".into(), false)
        );
    }

    #[test]
    fn template_descriptions() {
        assert_eq!(
            template_description("$TTx\n$DS\nShows it.\nTwo lines.\n$DF\n<html>"),
            "Shows it.\nTwo lines."
        );
        assert_eq!(template_description("<html>"), "");
        assert!(template_description(built_in(RUFFLE).unwrap()).starts_with("Plays the movie"));
    }

    #[test]
    fn page_names() {
        let mut h = HtmlSettings::default();
        let fla = std::path::Path::new("/d/my movie.fla");
        assert_eq!(
            h.path(fla).unwrap(),
            std::path::Path::new("/d/my movie.html")
        );
        h.file = Some("page.htm".into());
        assert_eq!(
            h.path(fla).unwrap(),
            std::path::Path::new("/d/page.htm.html")
        );
        h.enabled = false;
        assert_eq!(h.path(fla), None);
    }
}
