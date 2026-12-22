//! Edit ▸ Find and Replace, as legacy 5.5 does it: text (in text fields, layer names, frame labels
//! and scripts), fonts, colours (of text, fills and strokes), and symbol, sound, video and bitmap
//! uses, in the current document or scene.
//!
//! A search gives result rows in legacy 5.5's order and wording: the scenes in order, then the
//! symbols; in a timeline layer by layer, a layer's name, then keyframe by keyframe its label, its
//! script, its elements. Each row has a location ("Scene 'S' -> Layer 'A' -> Frame '1'" for
//! elements; frame-level rows end "Scene 'S' -> Layer 'A", as legacy 5.5 shows them), the matched
//! item (the whole text, the script's line) and a type ("Text", "ActionScript", "Text Color",
//! "Shape Fill Color", "Symbol"…). Replace All replaces every row as one History step.

use ide_model::style::Fill;
use ide_model::{Document, Item, PageElement, TimelineRef};
use ide_render::fonts::FontDb;

use crate::{Command, ElementPath, Error};

/// Search in: the whole document (scenes, then symbols) or one scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Document,
    Scene(usize),
}

/// What a text search looks at and how it matches.
#[derive(Debug, Clone, PartialEq)]
pub struct TextQuery {
    pub find: String,
    pub whole_word: bool,
    pub match_case: bool,
    pub regex: bool,
    /// Text fields contents.
    pub text_fields: bool,
    /// Frames/Layers/Parameters: layer names, frame labels and component parameters' values.
    pub frames_layers: bool,
    /// Strings in ActionScript.
    pub as_strings: bool,
    /// ActionScript (all of a script).
    pub actionscript: bool,
}

impl Default for TextQuery {
    /// Legacy 5.5's settings: the four places on, the three options off.
    fn default() -> Self {
        Self {
            find: String::new(),
            whole_word: false,
            match_case: false,
            regex: false,
            text_fields: true,
            frames_layers: true,
            as_strings: true,
            actionscript: true,
        }
    }
}

/// A font style as the Font search's Style lists give it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontStyle {
    Plain,
    Bold,
    Italic,
    BoldItalic,
}

impl FontStyle {
    pub const ALL: [FontStyle; 4] = [Self::Plain, Self::Bold, Self::Italic, Self::BoldItalic];

    pub fn label(self) -> &'static str {
        match self {
            Self::Plain => "Plain",
            Self::Bold => "Bold",
            Self::Italic => "Italic",
            Self::BoldItalic => "BoldItalic",
        }
    }

    /// From a face's style name ("Bold Italic", "Oblique", "Regular").
    pub fn of_style(style: &str) -> Self {
        let s = style.to_ascii_lowercase();
        let bold = s.contains("bold") || s.contains("black") || s.contains("heavy");
        let italic = s.contains("italic") || s.contains("oblique");
        match (bold, italic) {
            (true, true) => Self::BoldItalic,
            (true, false) => Self::Bold,
            (false, true) => Self::Italic,
            (false, false) => Self::Plain,
        }
    }

    fn bold_italic(self) -> (bool, bool) {
        match self {
            Self::Plain => (false, false),
            Self::Bold => (true, false),
            Self::Italic => (false, true),
            Self::BoldItalic => (true, true),
        }
    }
}

/// A font search: each part `None` matches anything.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FontQuery {
    pub family: Option<String>,
    pub style: Option<FontStyle>,
    /// Sizes from..to (points).
    pub size: Option<(f64, f64)>,
}

/// A font replacement: each part `None` keeps what is there.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FontChange {
    pub family: Option<String>,
    pub style: Option<FontStyle>,
    pub size: Option<f64>,
}

/// A colour search: `#RRGGBB`, and where to look.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorQuery {
    pub color: String,
    pub text: bool,
    pub fills: bool,
    pub strokes: bool,
}

/// Library item uses: the For list's Symbol, Sound, Video and Bitmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Symbol,
    Sound,
    Video,
    Bitmap,
}

/// A search.
#[derive(Debug, Clone, PartialEq)]
pub enum Query {
    Text(TextQuery),
    Font(FontQuery),
    Color(ColorQuery),
    Item(ItemKind, String),
}

/// What a result row points at.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Characters `range` of a text field.
    TextField(ElementPath, (usize, usize)),
    /// Characters of a layer's name: timeline, layer.
    Layer(TimelineRef, usize, (usize, usize)),
    /// Characters of a keyframe's label: timeline, layer, start frame.
    Label(TimelineRef, usize, u32, (usize, usize)),
    /// Characters of a keyframe's script.
    Script(TimelineRef, usize, u32, (usize, usize)),
    /// Characters of a component instance's parameter (its name).
    Param(ElementPath, String, (usize, usize)),
    /// A text field (its font or colour).
    Text(ElementPath),
    /// Fill style `index` of a shape.
    Fill(ElementPath, u32),
    /// Stroke style `index` of a shape.
    Stroke(ElementPath, u32),
    /// A symbol, bitmap or video instance.
    Instance(ElementPath),
    /// A keyframe's sound: timeline, layer, start frame.
    Sound(TimelineRef, usize, u32),
}

impl Target {
    /// The element it is in (to select it), if any.
    pub fn element(&self) -> Option<&ElementPath> {
        match self {
            Self::TextField(p, _)
            | Self::Param(p, _, _)
            | Self::Text(p)
            | Self::Fill(p, _)
            | Self::Stroke(p, _)
            | Self::Instance(p) => Some(p),
            _ => None,
        }
    }

    /// The timeline, layer and frame it is on.
    pub fn frame(&self, doc: &Document) -> (TimelineRef, usize, u32) {
        match self {
            Self::Layer(t, l, _) => (t.clone(), *l, 0),
            Self::Label(t, l, f, _) | Self::Script(t, l, f, _) | Self::Sound(t, l, f) => {
                (t.clone(), *l, *f)
            }
            _ => {
                let p = self.element().expect("an element target");
                let start = doc
                    .timeline(&p.timeline)
                    .and_then(|tl| tl.layers.as_ref())
                    .and_then(|l| l.iter().nth(p.layer))
                    .and_then(|l| l.frames.as_ref())
                    .and_then(|f| f.iter().nth(p.keyframe))
                    .map_or(0, |f| f.index.unwrap_or(0));
                (p.timeline.clone(), p.layer, start)
            }
        }
    }

    /// The same place, its character range aside (occurrences in one text share it).
    fn place(&self) -> Target {
        let z = (0, 0);
        match self {
            Self::TextField(p, _) => Self::TextField(p.clone(), z),
            Self::Param(p, n, _) => Self::Param(p.clone(), n.clone(), z),
            Self::Layer(t, l, _) => Self::Layer(t.clone(), *l, z),
            Self::Label(t, l, f, _) => Self::Label(t.clone(), *l, *f, z),
            Self::Script(t, l, f, _) => Self::Script(t.clone(), *l, *f, z),
            other => other.clone(),
        }
    }

    fn range(&self) -> Option<(usize, usize)> {
        match self {
            Self::TextField(_, r)
            | Self::Param(_, _, r)
            | Self::Layer(_, _, r)
            | Self::Label(_, _, _, r)
            | Self::Script(_, _, _, r) => Some(*r),
            _ => None,
        }
    }

    fn with_range(&self, r: (usize, usize)) -> Target {
        match self {
            Self::TextField(p, _) => Self::TextField(p.clone(), r),
            Self::Param(p, n, _) => Self::Param(p.clone(), n.clone(), r),
            Self::Layer(t, l, _) => Self::Layer(t.clone(), *l, r),
            Self::Label(t, l, f, _) => Self::Label(t.clone(), *l, *f, r),
            Self::Script(t, l, f, _) => Self::Script(t.clone(), *l, *f, r),
            other => other.clone(),
        }
    }
}

/// Whether a text replacement can change what `t` points at: all but a component's parameters
/// that aren't free text (a Boolean, a List's choice, a Number…), which are only found.
pub fn replaceable(doc: &Document, t: &Target) -> bool {
    match t {
        Target::Param(p, name, _) => crate::component::params(doc, p)
            .iter()
            .flatten()
            .any(|x| x.name == *name && matches!(x.kind.as_str(), "String" | "Default" | "")),
        _ => true,
    }
}

/// A result row.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub location: String,
    pub matched: String,
    pub kind: &'static str,
    pub target: Target,
}

/// The panel's status line after a search (`Found %d items.`, legacy 5.5's own plural).
pub fn found_status(n: usize) -> String {
    format!("Found {n} items.")
}

/// The status line after Replace All.
pub fn replaced_status(n: usize) -> String {
    format!("Found and replaced {n} items.")
}

/// The timelines a search goes through, with their location names.
fn timelines(doc: &Document, scope: Scope) -> Vec<(TimelineRef, String)> {
    let mut out = Vec::new();
    let scenes = doc.dom.timelines.as_ref().map_or(0, |l| l.items.len());
    for i in 0..scenes {
        if matches!(scope, Scope::Scene(s) if s != i) {
            continue;
        }
        let t = TimelineRef::Scene(i);
        let name = doc
            .timeline(&t)
            .and_then(|tl| tl.name.clone())
            .unwrap_or_default();
        out.push((t, format!("Scene '{name}'")));
    }
    if scope == Scope::Document {
        for f in doc.symbols.values() {
            if let Some(n) = &f.item.name {
                out.push((TimelineRef::Symbol(n.clone()), format!("Symbol '{n}'")));
            }
        }
    }
    out
}

/// A text matcher.
struct Matcher(regex::Regex);

impl Matcher {
    fn new(q: &TextQuery) -> Result<Self, String> {
        let mut pat = if q.regex {
            q.find.clone()
        } else {
            regex::escape(&q.find)
        };
        if q.whole_word {
            pat = format!(r"\b(?:{pat})\b");
        }
        regex::RegexBuilder::new(&pat)
            .case_insensitive(!q.match_case)
            .multi_line(true)
            .build()
            .map(Self)
            .map_err(|e| e.to_string())
    }

    /// The matches in `s` as character ranges, the empty ones left out.
    fn find(&self, s: &str) -> Vec<(usize, usize)> {
        let idx: Vec<usize> = s.char_indices().map(|(b, _)| b).collect();
        let ch = |b: usize| idx.partition_point(|&x| x < b);
        self.0
            .find_iter(s)
            .filter(|m| !m.is_empty())
            .map(|m| (ch(m.start()), ch(m.end())))
            .collect()
    }

    /// What replaces characters `r` of `s` (`$1` and the like when searching by regular
    /// expression).
    fn replacement(&self, s: &str, r: (usize, usize), with: &str, regex: bool) -> String {
        if !regex {
            return with.to_owned();
        }
        let b = |c: usize| s.char_indices().nth(c).map_or(s.len(), |(b, _)| b);
        let (sb, eb) = (b(r.0), b(r.1));
        match self
            .0
            .captures_at(s, sb)
            .filter(|c| c.get(0).map(|m| m.start()) == Some(sb))
        {
            Some(c) if c.get(0).map(|m| m.end()) == Some(eb) => {
                let mut out = String::new();
                c.expand(with, &mut out);
                out
            }
            _ => with.to_owned(),
        }
    }
}

/// The text fields in an element list (groups' members too).
fn walk_elements<'a>(
    list: &'a ide_model::List<PageElement>,
    base: &ElementPath,
    out: &mut Vec<(ElementPath, &'a PageElement)>,
) {
    for (i, it) in list.items.iter().enumerate() {
        let Item::Typed(e) = it else { continue };
        let mut p = base.clone();
        p.element.push(i);
        out.push((p.clone(), e));
        if let PageElement::Group(g) = e
            && let Some(m) = &g.members
        {
            walk_elements(m, &p, out);
        }
    }
}

fn field_text(t: &ide_model::element::Text) -> String {
    crate::text::chars(t).iter().map(|c| c.0).collect()
}

/// The line of `s` holding character `at` (a script's matched item).
fn line_at(s: &[char], at: usize) -> String {
    let at = at.min(s.len());
    let is_nl = |c: &char| *c == '\n' || *c == '\r';
    let a = s[..at].iter().rposition(is_nl).map_or(0, |i| i + 1);
    let b = s[at..].iter().position(is_nl).map_or(s.len(), |i| at + i);
    s[a..b].iter().collect()
}

/// The string literals of a script (character ranges inside the quotes), comments skipped.
fn script_strings(s: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            '/' if s.get(i + 1) == Some(&'/') => {
                while i < s.len() && s[i] != '\n' && s[i] != '\r' {
                    i += 1;
                }
            }
            '/' if s.get(i + 1) == Some(&'*') => {
                i += 2;
                while i < s.len() && !(s[i] == '*' && s.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            q @ ('"' | '\'') => {
                let start = i + 1;
                i += 1;
                while i < s.len() && s[i] != q && s[i] != '\n' {
                    if s[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                out.push((start, i.min(s.len())));
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// A face's family and style: from the fonts when installed, else from its PostScript name
/// ("Times-Bold": Times, Bold); device fonts by their own names.
pub fn family_style(fonts: Option<&FontDb>, face: &str) -> (String, FontStyle) {
    if face.starts_with('_') {
        return (face.to_owned(), FontStyle::Plain);
    }
    if let Some(x) = fonts.and_then(|d| d.find(face, false, false))
        && [&x.postscript, &x.family, &x.legacy_family, &x.mac_full]
            .iter()
            .any(|n| n.eq_ignore_ascii_case(face))
    {
        return (x.family.clone(), FontStyle::of_style(&x.style));
    }
    match face.split_once('-') {
        Some((fam, st)) => (fam.to_owned(), FontStyle::of_style(st)),
        None => (face.to_owned(), FontStyle::Plain),
    }
}

/// The face for `family` in `style`: the installed face, else the family's name as it is.
fn face_for(fonts: Option<&FontDb>, family: &str, style: FontStyle) -> String {
    if family.starts_with('_') {
        return family.to_owned();
    }
    let (bold, italic) = style.bold_italic();
    fonts
        .and_then(|d| {
            d.styles(family)
                .into_iter()
                .find(|f| FontStyle::of_style(&f.style) == style)
                .or_else(|| d.find(family, bold, italic))
        })
        .map_or_else(|| family.to_owned(), |f| f.postscript.clone())
}

/// The text attributes' font (face, family, style, size) as a search sees them.
fn attrs_font(
    fonts: Option<&FontDb>,
    a: &ide_model::element::TextAttrs,
) -> (String, FontStyle, f64) {
    let face = a.face.clone().unwrap_or_else(|| "Times-Roman".to_owned());
    let (family, style) = family_style(fonts, &face);
    (family, style, a.size.unwrap_or(12.0))
}

fn font_matches(fonts: Option<&FontDb>, q: &FontQuery, a: &ide_model::element::TextAttrs) -> bool {
    let (family, style, size) = attrs_font(fonts, a);
    q.family
        .as_ref()
        .is_none_or(|f| f.eq_ignore_ascii_case(&family))
        && q.style.is_none_or(|s| s == style)
        && q.size.is_none_or(|(lo, hi)| size >= lo && size <= hi)
}

/// A field sized again for its new text, as the app sizes edited text (with the fonts).
fn refit(mut t: ide_model::element::Text, fonts: Option<&FontDb>) -> ide_model::element::Text {
    if let Some(f) = fonts {
        let (width, height) = ide_render::text::measure(&t, f, ide_render::text::Platform::Windows);
        crate::text::fit(&mut t, crate::text::Measure { width, height });
    }
    t
}

fn same_color(a: Option<&str>, b: &str) -> bool {
    a.unwrap_or("#000000").eq_ignore_ascii_case(b)
}

fn solid_color(f: Option<&Fill>) -> Option<&str> {
    match f {
        Some(Fill::Solid(s)) => Some(s.color.as_deref().unwrap_or("#000000")),
        _ => None,
    }
}

/// Searches `doc`. A text search with a bad regular expression is an error (its message).
pub fn find(
    doc: &Document,
    scope: Scope,
    q: &Query,
    fonts: Option<&FontDb>,
) -> Result<Vec<Found>, String> {
    let matcher = match q {
        Query::Text(t) if t.find.is_empty() => return Ok(Vec::new()),
        Query::Text(t) => Some(Matcher::new(t)?),
        _ => None,
    };
    let mut out = Vec::new();
    for (t, tl_name) in timelines(doc, scope) {
        let Some(tl) = doc.timeline(&t) else { continue };
        for (li, layer) in tl.layers.iter().flat_map(|l| l.items.iter()).enumerate() {
            let Item::Typed(layer) = layer else { continue };
            let lname = layer.name.clone().unwrap_or_default();
            // Frame-level rows: "Scene 'S' -> Layer 'A", as legacy 5.5 shows them.
            let short = format!("{tl_name} -> Layer '{lname}");
            if let (Query::Text(tq), Some(m)) = (q, &matcher)
                && tq.frames_layers
            {
                for r in m.find(&lname) {
                    out.push(Found {
                        location: short.clone(),
                        matched: lname.clone(),
                        kind: "Layer Label",
                        target: Target::Layer(t.clone(), li, r),
                    });
                }
            }
            for (ki, fr) in layer.frames.iter().flat_map(|l| l.iter()).enumerate() {
                let start = fr.index.unwrap_or(0);
                let long = format!("{tl_name} -> Layer '{lname}' -> Frame '{}'", start + 1);
                match (q, &matcher) {
                    (Query::Text(tq), Some(m)) => {
                        if tq.frames_layers
                            && let Some(n) = &fr.name
                        {
                            for r in m.find(n) {
                                out.push(Found {
                                    location: short.clone(),
                                    matched: n.clone(),
                                    kind: "Frame Label",
                                    target: Target::Label(t.clone(), li, start, r),
                                });
                            }
                        }
                        if (tq.actionscript || tq.as_strings)
                            && let Some(sc) = fr.script()
                        {
                            let chars: Vec<char> = sc.chars().collect();
                            let strings = script_strings(&chars);
                            for r in m.find(&sc) {
                                let in_string = strings.iter().any(|&(a, b)| r.0 >= a && r.1 <= b);
                                if !(tq.actionscript || in_string) {
                                    continue;
                                }
                                out.push(Found {
                                    location: short.clone(),
                                    matched: line_at(&chars, r.0),
                                    kind: "ActionScript",
                                    target: Target::Script(t.clone(), li, start, r),
                                });
                            }
                        }
                    }
                    (Query::Item(ItemKind::Sound, name), _)
                        if fr.sound_name.as_deref() == Some(name.as_str()) =>
                    {
                        out.push(Found {
                            location: short.clone(),
                            matched: name.clone(),
                            kind: "Sound",
                            target: Target::Sound(t.clone(), li, start),
                        });
                    }
                    _ => {}
                }
                let Some(els) = &fr.elements else { continue };
                let base = ElementPath {
                    timeline: t.clone(),
                    layer: li,
                    keyframe: ki,
                    element: Vec::new(),
                };
                let mut all = Vec::new();
                walk_elements(els, &base, &mut all);
                for (p, e) in all {
                    let merge = matches!(e, PageElement::Shape(s)
                        if s.is_drawing_object != Some(true) && p.element.len() == 1);
                    let loc = if merge { short.clone() } else { long.clone() };
                    match (q, e) {
                        (Query::Text(tq), PageElement::Text(tx)) if tq.text_fields => {
                            let s = field_text(tx);
                            for r in matcher.as_ref().map(|m| m.find(&s)).unwrap_or_default() {
                                out.push(Found {
                                    location: loc.clone(),
                                    matched: s.clone(),
                                    kind: "Text",
                                    target: Target::TextField(p.clone(), r),
                                });
                            }
                        }
                        // A component's parameters by their values, not their names. Legacy 5.5
                        // goes on in each parameter from where the last match ended in the one
                        // before, so misses some; not copied.
                        (Query::Text(tq), PageElement::SymbolInstance(_)) if tq.frames_layers => {
                            for x in crate::component::params(doc, &p).unwrap_or_default() {
                                let m = matcher.as_ref().map(|m| m.find(&x.value));
                                for r in m.unwrap_or_default() {
                                    out.push(Found {
                                        location: loc.clone(),
                                        matched: x.value.clone(),
                                        kind: "Component Data",
                                        target: Target::Param(p.clone(), x.name.clone(), r),
                                    });
                                }
                            }
                        }
                        (Query::Font(fq), PageElement::Text(tx)) => {
                            if crate::text::chars(tx)
                                .iter()
                                .any(|(_, a)| font_matches(fonts, fq, a))
                            {
                                out.push(Found {
                                    location: loc,
                                    matched: field_text(tx),
                                    kind: "Text",
                                    target: Target::Text(p.clone()),
                                });
                            }
                        }
                        (Query::Color(cq), PageElement::Text(tx)) if cq.text => {
                            let any = tx
                                .text_runs
                                .iter()
                                .flat_map(|l| l.iter())
                                .filter_map(|r| r.text_attrs.as_ref().and_then(|w| w.get()))
                                .any(|a| same_color(a.fill_color.as_deref(), &cq.color));
                            if any {
                                out.push(Found {
                                    location: loc,
                                    matched: field_text(tx),
                                    kind: "Text Color",
                                    target: Target::Text(p.clone()),
                                });
                            }
                        }
                        (Query::Color(cq), PageElement::Shape(sh)) => {
                            if cq.fills {
                                for f in sh.fills.iter().flat_map(|l| l.iter()) {
                                    if solid_color(f.fill.as_ref())
                                        .is_some_and(|c| same_color(Some(c), &cq.color))
                                    {
                                        out.push(Found {
                                            location: loc.clone(),
                                            matched: String::new(),
                                            kind: "Shape Fill Color",
                                            target: Target::Fill(p.clone(), f.index.unwrap_or(0)),
                                        });
                                    }
                                }
                            }
                            if cq.strokes {
                                for s in sh.strokes.iter().flat_map(|l| l.iter()) {
                                    let c = s
                                        .stroke
                                        .as_ref()
                                        .and_then(|k| k.fill.as_ref())
                                        .and_then(|w| solid_color(w.get()));
                                    if c.is_some_and(|c| same_color(Some(c), &cq.color)) {
                                        out.push(Found {
                                            location: loc.clone(),
                                            matched: String::new(),
                                            kind: "Shape Stroke Color",
                                            target: Target::Stroke(p.clone(), s.index.unwrap_or(0)),
                                        });
                                    }
                                }
                            }
                        }
                        (Query::Item(kind, name), e) => {
                            let (used, label) = match (kind, e) {
                                (ItemKind::Symbol, PageElement::SymbolInstance(i)) => {
                                    (i.library_item_name.as_deref(), "Symbol")
                                }
                                (ItemKind::Bitmap, PageElement::BitmapInstance(b)) => {
                                    (b.library_item_name.as_deref(), "Bitmap")
                                }
                                (ItemKind::Video, PageElement::Video(v)) => {
                                    (v.library_item_name.as_deref(), "Video")
                                }
                                _ => (None, ""),
                            };
                            if used == Some(name.as_str()) {
                                out.push(Found {
                                    location: loc,
                                    matched: name.clone(),
                                    kind: label,
                                    target: Target::Instance(p.clone()),
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(out)
}

/// What a replacement puts in.
#[derive(Debug, Clone, PartialEq)]
pub enum Replacement {
    Text(String),
    Font(FontChange),
    Color(String),
    Item(String),
}

/// The text a target's characters are in.
fn target_text(doc: &Document, t: &Target) -> Option<String> {
    let keyframe = |tl: &TimelineRef, li: usize, f: u32| {
        doc.timeline(tl)?
            .layers
            .as_ref()?
            .iter()
            .nth(li)?
            .frames
            .as_ref()?
            .iter()
            .find(|fr| fr.index.unwrap_or(0) == f)
            .cloned()
    };
    match t {
        Target::TextField(p, _) => match crate::element(doc, p)? {
            PageElement::Text(tx) => Some(field_text(tx)),
            _ => None,
        },
        Target::Param(p, name, _) => crate::component::params(doc, p)?
            .into_iter()
            .find(|x| x.name == *name)
            .map(|x| x.value),
        Target::Layer(tl, li, _) => doc
            .timeline(tl)?
            .layers
            .as_ref()?
            .iter()
            .nth(*li)?
            .name
            .clone(),
        Target::Label(tl, li, f, _) => keyframe(tl, *li, *f)?.name,
        Target::Script(tl, li, f, _) => keyframe(tl, *li, *f)?.script(),
        _ => None,
    }
}

/// The command for one row's replacement on `doc` (as it is now), and the row's matched
/// item as it shows before it is replaced.
fn replace_one(
    doc: &Document,
    found: &Found,
    with: &Replacement,
    query: &Query,
    fonts: Option<&FontDb>,
    now: u64,
) -> Result<(Command, String), Error> {
    let t = &found.target;
    if let (Some(r), Replacement::Text(w), Query::Text(tq)) = (t.range(), with, query) {
        let old = target_text(doc, t).ok_or(Error::NoElement)?;
        let chars: Vec<char> = old.chars().collect();
        if r.1 > chars.len() {
            return Err(Error::NoElement);
        }
        let m = Matcher::new(tq).map_err(|_| Error::Unsupported)?;
        let new_part = m.replacement(&old, r, w, tq.regex);
        let mut s = chars.clone();
        s.splice(r.0..r.1, new_part.chars());
        let s: String = s.into_iter().collect();
        let shown = match t {
            Target::Script(..) => line_at(&chars, r.0),
            _ => old.clone(),
        };
        let cmd = match t {
            Target::TextField(p, _) => {
                let Some(PageElement::Text(tx)) = crate::element(doc, p) else {
                    return Err(Error::NoElement);
                };
                Command::Replace {
                    path: p.clone(),
                    element: Box::new(PageElement::Text(refit(
                        crate::text::replace(tx, r.0, r.1, &new_part),
                        fonts,
                    ))),
                }
            }
            Target::Param(p, name, _) if replaceable(doc, t) => {
                crate::component::set(doc, std::slice::from_ref(p), name, &s)?
            }
            Target::Layer(tl, li, _) => {
                crate::layers::set_layer(doc, tl, &[*li], &crate::layers::Prop::Name(s))?
            }
            Target::Label(tl, li, f, _) => {
                let kind = doc
                    .timeline(tl)
                    .and_then(|x| x.layers.as_ref())
                    .and_then(|l| l.iter().nth(*li))
                    .and_then(|l| l.frames.as_ref())
                    .and_then(|fs| fs.iter().find(|fr| fr.index.unwrap_or(0) == *f))
                    .and_then(|fr| fr.label_type.clone());
                let kind = match kind.as_deref() {
                    Some("comment") => crate::frames::LabelType::Comment,
                    Some("anchor") => crate::frames::LabelType::Anchor,
                    _ => crate::frames::LabelType::Name,
                };
                crate::frames::apply(
                    doc,
                    tl,
                    &[*li],
                    &crate::frames::Op::Label(*f, Some((s, kind))),
                    now,
                )?
            }
            Target::Script(tl, li, f, _) => crate::frames::apply(
                doc,
                tl,
                &[*li],
                &crate::frames::Op::Script(*f, Some(s)),
                now,
            )?,
            _ => return Err(Error::Unsupported),
        };
        return Ok((cmd, shown));
    }
    let shown = found.matched.clone();
    let cmd = match (t, with) {
        (Target::Text(p), Replacement::Font(ch)) => {
            let Some(PageElement::Text(tx)) = crate::element(doc, p) else {
                return Err(Error::NoElement);
            };
            let Query::Font(fq) = query else {
                return Err(Error::Unsupported);
            };
            let mut cs = crate::text::chars(tx);
            let field = crate::text::Field::of(tx);
            for (_, a) in &mut cs {
                if !font_matches(fonts, fq, a) {
                    continue;
                }
                let (family, style, _) = attrs_font(fonts, a);
                if ch.family.is_some() || ch.style.is_some() {
                    let fam = ch.family.clone().unwrap_or(family);
                    a.face = Some(face_for(fonts, &fam, ch.style.unwrap_or(style)));
                    a.bold = None;
                    a.italic = None;
                }
                if let Some(sz) = ch.size {
                    a.size = Some(sz);
                }
                crate::text::normalize(a, &field);
            }
            let mut nt = tx.clone();
            let empty = cs.first().map(|c| c.1.clone()).unwrap_or_default();
            nt.text_runs = Some(crate::text::runs(&cs, &empty));
            Command::Replace {
                path: p.clone(),
                element: Box::new(PageElement::Text(refit(nt, fonts))),
            }
        }
        (Target::Text(p), Replacement::Color(c)) => {
            let Some(PageElement::Text(tx)) = crate::element(doc, p) else {
                return Err(Error::NoElement);
            };
            let Query::Color(cq) = query else {
                return Err(Error::Unsupported);
            };
            let mut cs = crate::text::chars(tx);
            let field = crate::text::Field::of(tx);
            for (_, a) in &mut cs {
                if same_color(a.fill_color.as_deref(), &cq.color) {
                    a.fill_color = Some(c.to_uppercase());
                    crate::text::normalize(a, &field);
                }
            }
            let mut nt = tx.clone();
            let empty = cs.first().map(|c| c.1.clone()).unwrap_or_default();
            nt.text_runs = Some(crate::text::runs(&cs, &empty));
            Command::Replace {
                path: p.clone(),
                element: Box::new(PageElement::Text(nt)),
            }
        }
        (Target::Fill(p, i) | Target::Stroke(p, i), Replacement::Color(c)) => {
            let Some(PageElement::Shape(sh)) = crate::element(doc, p) else {
                return Err(Error::NoElement);
            };
            let mut sh = sh.clone();
            let set = |f: &mut Fill| {
                if let Fill::Solid(s) = f {
                    s.color = Some(c.to_uppercase()).filter(|c| c != "#000000");
                }
            };
            if matches!(t, Target::Fill(..)) {
                let st = sh
                    .fills
                    .as_mut()
                    .and_then(|l| l.iter_mut().find(|f| f.index == Some(*i)))
                    .ok_or(Error::NoElement)?;
                st.fill.as_mut().map(set);
            } else {
                let st = sh
                    .strokes
                    .as_mut()
                    .and_then(|l| l.iter_mut().find(|f| f.index == Some(*i)))
                    .ok_or(Error::NoElement)?;
                if let Some(f) = st
                    .stroke
                    .as_mut()
                    .and_then(|k| k.fill.as_mut())
                    .and_then(|w| w.get_mut())
                {
                    set(f);
                }
            }
            Command::Replace {
                path: p.clone(),
                element: Box::new(PageElement::Shape(sh)),
            }
        }
        (Target::Instance(p), Replacement::Item(name)) => {
            crate::symbol::swap(doc, std::slice::from_ref(p), name)?
        }
        (Target::Sound(tl, li, f), Replacement::Item(name)) => {
            let fr = doc
                .timeline(tl)
                .and_then(|x| x.layers.as_ref())
                .and_then(|l| l.iter().nth(*li))
                .and_then(|l| l.frames.as_ref())
                .and_then(|fs| fs.iter().find(|fr| fr.index.unwrap_or(0) == *f))
                .ok_or(Error::NoElement)?;
            let mut snd = crate::sound::FrameSound::of(fr).ok_or(Error::NoElement)?;
            snd.name = name.clone();
            crate::frames::apply(
                doc,
                tl,
                &[*li],
                &crate::frames::Op::Sound(*f, Some(snd)),
                now,
            )?
        }
        _ => return Err(Error::Unsupported),
    };
    Ok((cmd, shown))
}

/// Replace: the row `found` replaced (one History step), if it is still there.
pub fn replace(
    doc: &Document,
    found: &Found,
    query: &Query,
    with: &Replacement,
    fonts: Option<&FontDb>,
    now: u64,
) -> Result<Command, Error> {
    replace_one(doc, found, with, query, fonts, now).map(|r| r.0)
}

/// Replace All: every row of the search replaced, as one step, and the rows as they showed while
/// being replaced (legacy 5.5 lists each occurrence of a text with the ones before it already
/// replaced). Component parameters that aren't free text are left out ([`replaceable`]).
pub fn replace_all(
    doc: &Document,
    scope: Scope,
    query: &Query,
    with: &Replacement,
    fonts: Option<&FontDb>,
    now: u64,
) -> Result<(Command, Vec<Found>), String> {
    let mut rows = find(doc, scope, query, fonts)?;
    rows.retain(|r| replaceable(doc, &r.target));
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    let mut shown = Vec::new();
    // Characters each text has gained so far (occurrences after a replaced one move).
    let mut shift: Vec<(Target, isize)> = Vec::new();
    for row in rows {
        let place = row.target.place();
        let d = shift.iter().find(|(p, _)| *p == place).map_or(0, |s| s.1);
        let target = match row.target.range() {
            Some((a, b)) => row
                .target
                .with_range(((a as isize + d) as usize, (b as isize + d) as usize)),
            None => row.target.clone(),
        };
        let row = Found { target, ..row };
        let before = target_text(&work, &row.target).map(|s| s.chars().count());
        let (cmd, matched) =
            replace_one(&work, &row, with, query, fonts, now).map_err(|e| e.to_string())?;
        crate::apply(&mut work, &cmd).map_err(|e| e.to_string())?;
        if let (Some(b), Some(a)) = (
            before,
            target_text(&work, &row.target).map(|s| s.chars().count()),
        ) {
            let delta = a as isize - b as isize;
            match shift.iter_mut().find(|(p, _)| *p == place) {
                Some(s) => s.1 += delta,
                None => shift.push((place, delta)),
            }
        }
        cmds.push(cmd);
        shown.push(Found { matched, ..row });
    }
    Ok((Command::Batch(cmds), shown))
}

/// The names the Symbol, Sound, Video and Bitmap searches offer: the library's items of
/// that kind, in library order.
pub fn item_names(doc: &Document, kind: ItemKind) -> Vec<String> {
    match kind {
        ItemKind::Symbol => doc
            .symbols
            .values()
            .filter_map(|f| f.item.name.clone())
            .collect(),
        _ => {
            let want = match kind {
                ItemKind::Sound => "DOMSoundItem",
                ItemKind::Video => "DOMVideoItem",
                _ => "DOMBitmapItem",
            };
            doc.dom
                .media
                .iter()
                .flat_map(|l| l.iter())
                .filter(|m| m.kind == want)
                .filter_map(|m| m.name.clone())
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matcher_options() {
        let q = |find: &str, ww: bool, mc: bool, re: bool| {
            Matcher::new(&TextQuery {
                find: find.into(),
                whole_word: ww,
                match_case: mc,
                regex: re,
                ..Default::default()
            })
            .unwrap()
        };
        // Legacy 5.5's defaults: case-insensitive, inside words too.
        assert_eq!(
            q("hello", false, false, false).find("hello world Hello"),
            [(0, 5), (12, 17)]
        );
        assert_eq!(
            q("hello", false, false, false).find("say helloworld"),
            [(4, 9)]
        );
        assert_eq!(q("hello", true, false, false).find("say helloworld"), []);
        assert_eq!(q("hello", false, true, false).find("hello Hello"), [(0, 5)]);
        assert_eq!(q("a.c", false, false, false).find("abc a.c"), [(4, 7)]);
        assert_eq!(
            q("a.c", false, false, true).find("abc a.c"),
            [(0, 3), (4, 7)]
        );
        // Character offsets, not bytes.
        assert_eq!(q("b", false, false, false).find("éb"), [(1, 2)]);
        let m = q("(h)(i)", false, false, true);
        assert_eq!(m.replacement("hi there", (0, 2), "$2$1", true), "ih");
        assert!(
            Matcher::new(&TextQuery {
                find: "(".into(),
                regex: true,
                ..Default::default()
            })
            .is_err()
        );
    }

    #[test]
    fn script_lines_and_strings() {
        let s: Vec<char> = "var s = \"hello there\";\nvar hello = 1;\n"
            .chars()
            .collect();
        assert_eq!(line_at(&s, 10), "var s = \"hello there\";");
        assert_eq!(line_at(&s, 28), "var hello = 1;");
        assert_eq!(script_strings(&s), [(9, 20)]);
    }

    #[test]
    fn styles_from_names() {
        assert_eq!(FontStyle::of_style("Bold Italic"), FontStyle::BoldItalic);
        assert_eq!(FontStyle::of_style("Oblique"), FontStyle::Italic);
        assert_eq!(FontStyle::of_style("Regular"), FontStyle::Plain);
        assert_eq!(
            family_style(None, "Times-Bold"),
            ("Times".into(), FontStyle::Bold)
        );
        assert_eq!(
            family_style(None, "_sans"),
            ("_sans".into(), FontStyle::Plain)
        );
    }
}
