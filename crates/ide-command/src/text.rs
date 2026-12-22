//! Classic text: making text fields with the Text tool and editing their characters, character and
//! paragraph attributes and field settings, written as legacy 5.5 writes them.
//!
//! What legacy 5.5 writes (JSFL probes, jobs m5-text2/3, and text made with the Text tool over VNC,
//! job gui-text):
//! - A new field: `<DOMStaticText>` (or `DOMDynamicText` / `DOMInputText`) with `width`,
//!   `height`, `autoExpand="true"` when it was a click (not a drag), `isSelectable="false"`
//!   when not selectable; a matrix placing it; one `<DOMTextRun>`.
//! - `DOMTextAttrs`: `alignment` unless left, `aliasText="false"` (anti-alias for
//!   readability), `autoKern="false"` only when off, spacing and margins when not 0 (line
//!   spacing when not 2), `size` unless 12, always `bitmapSize` (twenty times the size),
//!   `face` as the font's PostScript name (bold and italic are in the face), `fillColor`.
//! - Paragraph breaks are CR (`&#xD;` in the file). An empty field keeps one empty run with
//!   its attributes.
//! - The field's height is its lines' sizes plus the line spacing between them; an
//!   auto-sized field's width is its widest line.

use crate::{Command, Error, FramePath};
use ide_model::element::{TextAttrs, TextRun, TextValue};
use ide_model::node::Wrapped;
use ide_model::{Document, Item, List, PageElement, Text};

/// Static, dynamic or input text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Static,
    Dynamic,
    Input,
}

impl Kind {
    pub fn element(self) -> &'static str {
        match self {
            Self::Static => "DOMStaticText",
            Self::Dynamic => "DOMDynamicText",
            Self::Input => "DOMInputText",
        }
    }
    pub fn of(element: &str) -> Self {
        match element {
            "DOMDynamicText" => Self::Dynamic,
            "DOMInputText" => Self::Input,
            _ => Self::Static,
        }
    }
}

/// A field's settings (the Properties panel's, or the Text tool's for new text).
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub kind: Kind,
    /// Instance name (dynamic and input text).
    pub name: Option<String>,
    /// "single line" (absent in the file), "multiline" or "multiline no wrap".
    pub line_type: String,
    pub selectable: bool,
    pub html: bool,
    pub border: bool,
    /// Text ▸ Scrollable (dynamic and input text).
    pub scrollable: bool,
    /// `fontRenderingMode` ("bitmap", "device", "standard", "advanced"); `None` is
    /// anti-alias for readability.
    pub render_mode: Option<String>,
    pub variable: Option<String>,
    pub max_chars: Option<u32>,
    /// Static text's `orientation`: "vertical right to left" or "vertical left to right";
    /// `None` is horizontal.
    pub orientation: Option<String>,
    /// Custom anti-alias's thickness and sharpness (`antiAliasThickness`, `antiAliasSharpness`):
    /// kept, and saved, whatever the mode.
    pub custom_aa: (f64, f64),
}

/// `fontRenderingMode` for Custom anti-alias.
pub const CUSTOM_AA: &str = "customThicknessSharpness";

/// A Custom Anti-Aliasing number as legacy 5.5 keeps it: thickness within −200 … 200 (`sharpness`
/// false) or sharpness within −400 … 400, in single precision, written with 15 significant digits
/// (33.3 → 33.2999992370605).
pub fn custom_aa_value(v: f64, sharpness: bool) -> f64 {
    let lim = if sharpness { 400.0 } else { 200.0 };
    let f = f64::from(v.clamp(-lim, lim) as f32);
    format!("{f:.14e}").parse().unwrap_or(f)
}

/// The Custom Anti-Aliasing dialog's "ActionScript parameters": inside and outside cutoff
/// for a thickness and sharpness (fitted exactly to nine readings of legacy 5.5's dialog).
pub fn custom_aa_cutoffs(thickness: f64, sharpness: f64) -> (f64, f64) {
    let r = |v: f64| (v * 1e5).round() / 1e5 + 0.0;
    (
        r(0.56 - 0.0012 * thickness - 0.0006 * sharpness),
        r(-0.42 - 0.0012 * thickness + 0.0006 * sharpness),
    )
}

impl Default for Field {
    fn default() -> Self {
        Self {
            kind: Kind::Static,
            name: None,
            line_type: "single line".into(),
            selectable: false,
            html: false,
            border: false,
            scrollable: false,
            render_mode: None,
            variable: None,
            max_chars: None,
            orientation: None,
            custom_aa: (0.0, 0.0),
        }
    }
}

impl Field {
    /// The settings of an existing field.
    pub fn of(t: &Text) -> Self {
        Self {
            kind: Kind::of(&t.kind),
            name: t.name.clone().filter(|n| !n.is_empty()),
            line_type: t.line_type.clone().unwrap_or_else(|| "single line".into()),
            selectable: t.is_selectable != Some(false),
            html: t.render_as_html == Some(true),
            border: t.border == Some(true),
            scrollable: t.scrollable == Some(true),
            render_mode: t.font_rendering_mode.clone(),
            variable: t.variable_name.clone().filter(|n| !n.is_empty()),
            max_chars: t.max_characters,
            orientation: t
                .orientation
                .clone()
                .filter(|o| o.starts_with("vertical") && t.kind == "DOMStaticText"),
            custom_aa: (
                t.anti_alias_thickness.unwrap_or(0.0),
                t.anti_alias_sharpness.unwrap_or(0.0),
            ),
        }
    }

    /// `own` with what changed from `before` to this one: a change made in Properties, which
    /// shows the first of several fields, for each of the others.
    pub fn changes_onto(&self, before: &Field, own: &Field) -> Field {
        fn pick<T: PartialEq + Clone>(new: &T, before: &T, own: &T) -> T {
            if new == before { own } else { new }.clone()
        }
        Field {
            kind: pick(&self.kind, &before.kind, &own.kind),
            name: pick(&self.name, &before.name, &own.name),
            line_type: pick(&self.line_type, &before.line_type, &own.line_type),
            selectable: pick(&self.selectable, &before.selectable, &own.selectable),
            html: pick(&self.html, &before.html, &own.html),
            border: pick(&self.border, &before.border, &own.border),
            scrollable: pick(&self.scrollable, &before.scrollable, &own.scrollable),
            render_mode: pick(&self.render_mode, &before.render_mode, &own.render_mode),
            variable: pick(&self.variable, &before.variable, &own.variable),
            max_chars: pick(&self.max_chars, &before.max_chars, &own.max_chars),
            orientation: pick(&self.orientation, &before.orientation, &own.orientation),
            custom_aa: pick(&self.custom_aa, &before.custom_aa, &own.custom_aa),
        }
    }

    /// Writes these settings onto a field.
    pub fn apply(&self, t: &mut Text) {
        t.kind = self.kind.element().to_owned();
        let editable = self.kind != Kind::Static;
        t.name = self.name.clone().filter(|_| editable);
        t.line_type = (editable && self.line_type != "single line").then(|| self.line_type.clone());
        t.is_selectable = (!self.selectable && self.kind != Kind::Input).then_some(false);
        t.render_as_html = (editable && self.html).then_some(true);
        t.border = (editable && self.border).then_some(true);
        t.scrollable = (editable && self.scrollable).then_some(true);
        if t.font_rendering_mode != self.render_mode {
            t.font_rendering_mode = self.render_mode.clone();
            // The characters say whether the text is bitmap text too (see `normalize`).
            let alias = (self.render_mode.as_deref() != Some("bitmap")).then_some(false);
            let attrs = t.text_runs.iter_mut().flat_map(List::iter_mut);
            for a in attrs.filter_map(|r| r.text_attrs.as_mut()) {
                a.value.iter_mut().for_each(|a| a.alias_text = alias);
            }
        }
        t.anti_alias_thickness = (self.custom_aa.0 != 0.0).then_some(self.custom_aa.0);
        t.anti_alias_sharpness = (self.custom_aa.1 != 0.0).then_some(self.custom_aa.1);
        t.variable_name = self.variable.clone().filter(|_| editable);
        t.max_characters = self.max_chars.filter(|_| self.kind == Kind::Input);
        // Only static text is vertical. A new orientation sizes the box to the text again;
        // back to horizontal, the box's `top` goes into the matrix, so the text stays put.
        let orientation = self.orientation.clone().filter(|_| !editable);
        if orientation != t.orientation.clone().filter(|o| o.starts_with("vertical")) {
            if orientation.is_none()
                && let Some(top) = t.top.take()
            {
                let m = crate::element_matrix(&ide_model::PageElement::Text(t.clone()))
                    .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                let r = |v: f64| (v * 20.0).round() / 20.0;
                crate::set_matrix(
                    &mut t.matrix,
                    [
                        m[0],
                        m[1],
                        m[2],
                        m[3],
                        r(m[4] + m[2] * top),
                        r(m[5] + m[3] * top),
                    ],
                );
            }
            t.orientation = orientation;
            t.auto_expand = Some(true);
        }
    }
}

/// Character and paragraph attributes as legacy 5.5 writes them for new or changed text: the
/// defaults left out, `bitmapSize` with `size`, anti-alias for readability.
pub fn normalize(a: &mut TextAttrs, field: &Field) {
    if a.alignment.as_deref() == Some("left") {
        a.alignment = None;
    }
    // `aliasText="false"` for every anti-alias mode but Bitmap text.
    a.alias_text = (field.render_mode.as_deref() != Some("bitmap")).then_some(false);
    if a.auto_kern == Some(true) {
        a.auto_kern = None;
    }
    if a.rotation == Some(false) {
        a.rotation = None;
    }
    let size = a.size.unwrap_or(12.0);
    a.size = (size != 12.0).then_some(size);
    a.bitmap_size = Some((size * 20.0).round());
    for v in [
        &mut a.indent,
        &mut a.left_margin,
        &mut a.right_margin,
        &mut a.letter_spacing,
    ] {
        if *v == Some(0.0) {
            *v = None;
        }
    }
    if a.line_spacing == Some(2.0) {
        a.line_spacing = None;
    }
    // Black is the default colour, left out like the others; colours in upper case.
    a.fill_color = a
        .fill_color
        .take()
        .map(|c| c.to_uppercase())
        .filter(|c| c != "#000000");
    // Only what the face lacks is flagged (its own bold and italic are in its name), and only when
    // on.
    a.bold = a.bold.filter(|b| *b);
    a.italic = a.italic.filter(|i| *i);
}

/// The characters of a field, each with its attributes.
pub fn chars(t: &Text) -> Vec<(char, TextAttrs)> {
    let mut out = Vec::new();
    for r in t.text_runs.iter().flat_map(List::iter) {
        let a = r
            .text_attrs
            .as_ref()
            .and_then(|w| w.get())
            .cloned()
            .unwrap_or_default();
        for ch in r
            .characters
            .as_ref()
            .map_or("", |c| c.text.as_str())
            .chars()
        {
            out.push((if ch == '\n' { '\r' } else { ch }, a.clone()));
        }
    }
    out
}

/// The attributes of the first run (what an empty field keeps).
fn first_attrs(t: &Text) -> TextAttrs {
    t.text_runs
        .iter()
        .flat_map(List::iter)
        .find_map(|r| r.text_attrs.as_ref().and_then(|w| w.get()).cloned())
        .unwrap_or_default()
}

fn run(text: String, a: TextAttrs) -> TextRun {
    TextRun {
        characters: Some(TextValue {
            name: "characters".into(),
            text,
            ..Default::default()
        }),
        text_attrs: Some(Wrapped::new("textAttrs", a)),
        ..Default::default()
    }
}

/// Runs from characters: one per stretch of equal attributes (one empty run, with
/// `empty`'s attributes, for no characters).
pub fn runs(chars: &[(char, TextAttrs)], empty: &TextAttrs) -> List<TextRun> {
    let mut list = List::new("textRuns");
    let mut cur: Option<(String, TextAttrs)> = None;
    for (ch, a) in chars {
        match &mut cur {
            Some((s, b)) if b == a => s.push(*ch),
            _ => {
                if let Some((s, b)) = cur.take() {
                    list.items.push(Item::Typed(run(s, b)));
                }
                cur = Some((ch.to_string(), a.clone()));
            }
        }
    }
    match cur {
        Some((s, b)) => list.items.push(Item::Typed(run(s, b))),
        None => list
            .items
            .push(Item::Typed(run(String::new(), empty.clone()))),
    }
    list
}

/// The field's text with characters `from..to` replaced by `insert`. The new characters
/// take the attributes of the character before them (else the first one's).
pub fn replace(t: &Text, from: usize, to: usize, insert: &str) -> Text {
    let mut cs = chars(t);
    let (from, to) = (from.min(cs.len()), to.min(cs.len()).max(from.min(cs.len())));
    let a = if from > 0 {
        cs[from - 1].1.clone()
    } else {
        cs.get(to).map_or_else(|| first_attrs(t), |c| c.1.clone())
    };
    let new: Vec<(char, TextAttrs)> = insert
        .chars()
        .map(|c| (if c == '\n' { '\r' } else { c }, a.clone()))
        .collect();
    cs.splice(from..to, new);
    let mut out = t.clone();
    out.text_runs = Some(runs(&cs, &a));
    out
}

/// The field's text with characters `from..to` replaced by `insert`, each with its own attributes
/// (text copied from a field: legacy 5.5 pastes it formatted).
pub fn replace_styled(t: &Text, from: usize, to: usize, insert: &[(char, TextAttrs)]) -> Text {
    let mut cs = chars(t);
    let (from, to) = (from.min(cs.len()), to.min(cs.len()).max(from.min(cs.len())));
    let empty = cs.get(from).map_or_else(|| first_attrs(t), |c| c.1.clone());
    cs.splice(
        from..to,
        insert
            .iter()
            .map(|(c, a)| (if *c == '\n' { '\r' } else { *c }, a.clone())),
    );
    let mut out = t.clone();
    out.text_runs = Some(runs(&cs, &empty));
    out
}

/// The field with `f` applied to the attributes of characters `from..to` (all of them,
/// and the empty run, when `from == to`).
pub fn set_attrs(t: &Text, from: usize, to: usize, f: &dyn Fn(&mut TextAttrs)) -> Text {
    let field = Field::of(t);
    let mut cs = chars(t);
    let all = from >= to;
    let (from, to) = if all {
        (0, cs.len())
    } else {
        (from, to.min(cs.len()))
    };
    for (_, a) in &mut cs[from..to] {
        f(a);
        normalize(a, &field);
    }
    let mut empty = first_attrs(t);
    if all {
        f(&mut empty);
        normalize(&mut empty, &field);
    }
    let mut out = t.clone();
    out.text_runs = Some(runs(&cs, &empty));
    out
}

/// `textAttrs.aliasText` set from a script, on the whole field whatever the range: true turns
/// Anti-alias for animation (`standard`) into Bitmap text, false turns that back, and the other
/// anti-alias modes stay.
pub fn set_alias(t: &Text, on: bool) -> Text {
    let mut t = t.clone();
    let mut field = Field::of(&t);
    let mode = match (field.render_mode.as_deref(), on) {
        (Some("standard"), true) => Some("bitmap"),
        (Some("bitmap"), false) => Some("standard"),
        _ => None,
    };
    if let Some(m) = mode {
        field.render_mode = Some(m.into());
        field.apply(&mut t);
    }
    let cs: Vec<(char, TextAttrs)> = chars(&t)
        .into_iter()
        .map(|(c, mut a)| {
            a.alias_text = (!on).then_some(false);
            (c, a)
        })
        .collect();
    let mut empty = first_attrs(&t);
    empty.alias_text = (!on).then_some(false);
    t.text_runs = Some(runs(&cs, &empty));
    t
}

/// A field's size, as measured (pixels): its widest line and its height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
    pub width: f64,
    pub height: f64,
}

/// Sets a field's height (and, auto-sized, its width) from `m`. Dynamic and input text
/// keep a taller height (set with the field's handle) and only grow to fit their text.
pub fn fit(t: &mut Text, m: Measure) {
    let r = |v: f64| (v * 20.0).round() / 20.0;
    // Vertical text: as wide as its columns (right to left keeps its right edge, so new
    // columns grow leftwards), as tall as its longest column when auto-sized.
    if let Some(o) = t
        .orientation
        .as_deref()
        .filter(|o| o.starts_with("vertical"))
    {
        let w = r(m.width);
        if o == "vertical right to left" {
            let right = t.left.unwrap_or(0.0) + t.width.unwrap_or(0.0);
            t.left = Some(r(right - w)).filter(|l| *l != 0.0);
        }
        t.width = Some(w);
        if t.auto_expand == Some(true) || t.height.is_none() {
            t.height = Some(r(m.height));
        }
        return;
    }
    if t.auto_expand == Some(true) {
        t.width = Some(r(m.width));
    }
    let h = r(m.height);
    t.height = Some(match (Kind::of(&t.kind), t.height) {
        (Kind::Dynamic | Kind::Input, Some(set)) if t.auto_expand != Some(true) => h.max(set),
        _ => h,
    });
}

fn is_vertical(t: &Text) -> bool {
    (t.orientation.as_deref()).is_some_and(|o| o.starts_with("vertical"))
}

/// The field with the handle of its box at `handle` (-1, 0 or 1 across and down) dragged by `by` in
/// its own coordinates, as legacy 5.5: the other side stays, the width is fixed from then on, and
/// static text's height follows its text (vertical text: its columns' length is set, the width
/// follows). Dynamic and input text are sized both ways, never lower than the text.
pub fn resize(
    t: &Text,
    handle: (i8, i8),
    by: (f64, f64),
    measure: impl Fn(&Text) -> Measure,
) -> Text {
    let r = |v: f64| (v.max(4.0) * 20.0).round() / 20.0;
    let (hx, hy) = (f64::from(handle.0), f64::from(handle.1));
    let (w0, h0) = (t.width.unwrap_or(0.0), t.height.unwrap_or(0.0));
    let mut n = t.clone();
    n.auto_expand = None;
    let vertical = is_vertical(t);
    let tall = vertical || Kind::of(&t.kind) != Kind::Static;
    if !vertical && hx != 0.0 {
        n.width = Some(r(w0 + hx * by.0));
    }
    if tall && hy != 0.0 {
        n.height = Some(r(h0 + hy * by.1));
    }
    let m = measure(&n);
    fit(&mut n, m);
    // The left or top side moves: the field's origin with it.
    let dx = if hx < 0.0 && !vertical {
        w0 - n.width.unwrap_or(0.0)
    } else {
        0.0
    };
    let dy = if hy < 0.0 && tall {
        h0 - n.height.unwrap_or(0.0)
    } else {
        0.0
    };
    if (dx, dy) != (0.0, 0.0) {
        let mut m = crate::get_matrix(&n.matrix);
        m[4] += m[0] * dx + m[2] * dy;
        m[5] += m[1] * dx + m[3] * dy;
        crate::set_matrix(&mut n.matrix, m);
    }
    n
}

/// A double-click on a field's handle: its width follows its text again; a dynamic or input
/// field keeps its height.
pub fn extend(t: &Text, measure: impl Fn(&Text) -> Measure) -> Text {
    let mut n = t.clone();
    n.auto_expand = Some(true);
    let m = measure(&n);
    fit(&mut n, m);
    if Kind::of(&t.kind) != Kind::Static
        && let (Some(old), Some(new)) = (t.height, n.height)
    {
        n.height = Some(old.max(new));
    }
    n
}

/// Where a new field goes: its text box's top left (pixels) and, for a fixed-width field,
/// its width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub at: (f64, f64),
    pub width: Option<f64>,
}

/// The Text tool: a new field on keyframe `frame` with its text box's top left at `at`
/// (pixels): auto-sized for a click, `width` pixels wide for a drag. `measure` lays the
/// field out. Returns the command and the new element's index.
pub fn new_text(
    doc: &Document,
    frame: &FramePath,
    place: Place,
    field: &Field,
    attrs: &TextAttrs,
    text: &str,
    measure: &dyn Fn(&Text) -> Measure,
) -> Result<(Command, usize), Error> {
    let t = field_of(place, field, attrs, text, measure);
    let mut list = crate::frame_ref(doc, frame)
        .ok_or(Error::NoElement)?
        .elements
        .clone()
        .unwrap_or_else(|| List::new("elements"));
    list.items.push(Item::Typed(PageElement::Text(t)));
    let i = list.items.len() - 1;
    Ok((
        Command::SetElements {
            frame: frame.clone(),
            elements: Some(list),
        },
        i,
    ))
}

/// Text copied in another program, as legacy 5.5 pastes it: static text of `face`, 12 points and
/// black whatever the Text tool is set to, wrapping in a field always 144 pixels wide.
pub fn pasted(text: &str, face: &str, measure: &dyn Fn(&Text) -> Measure) -> Text {
    let text: String = text
        .replace("\r\n", "\r")
        .chars()
        .map(|c| if c == '\n' { '\r' } else { c })
        .filter(|c| !c.is_control() || matches!(c, '\r' | '\t'))
        .collect();
    let mut t = field_of(
        Place {
            at: (0.0, 0.0),
            width: Some(144.0),
        },
        &Field::default(),
        &TextAttrs {
            face: Some(face.to_owned()),
            ..Default::default()
        },
        &text,
        measure,
    );
    for run in t.text_runs.iter_mut().flat_map(|l| l.iter_mut()) {
        if let Some(a) = run
            .text_attrs
            .as_mut()
            .and_then(|a| a.value.iter_mut().next())
        {
            a.bitmap_size = None;
        }
    }
    t
}

/// A field at `place` holding `text`, laid out.
fn field_of(
    place: Place,
    field: &Field,
    attrs: &TextAttrs,
    text: &str,
    measure: &dyn Fn(&Text) -> Measure,
) -> Text {
    let Place { at, width } = place;
    let mut a = attrs.clone();
    normalize(&mut a, field);
    let mut t = Text {
        kind: field.kind.element().to_owned(),
        auto_expand: width.is_none().then_some(true),
        width: width.map(|w| (w * 20.0).round() / 20.0),
        ..Default::default()
    };
    field.apply(&mut t);
    let cs: Vec<(char, TextAttrs)> = text
        .chars()
        .map(|c| (if c == '\n' { '\r' } else { c }, a.clone()))
        .collect();
    t.text_runs = Some(runs(&cs, &a));
    // The text box's 2-pixel gutter is outside the glyph origin.
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    crate::set_matrix(
        &mut t.matrix,
        [1.0, 0.0, 0.0, 1.0, tw(at.0 + 2.0), tw(at.1 + 2.0)],
    );
    let m = measure(&t);
    // Right-to-left vertical text starts its first column at the click (later ones grow
    // leftwards from there).
    if t.orientation.as_deref() == Some("vertical right to left") {
        t.width = Some(tw(m.width));
    }
    fit(&mut t, m);
    t
}

#[cfg(test)]
mod scrollable_tests {
    use super::*;
    use ide_model::node::XmlNode;

    /// Text ▸ Scrollable as legacy 5.5 saved it (`msg_txt` given border and scrollable):
    /// `scrollable` after `isSelectable`, before `border`; static text can't scroll.
    #[test]
    fn scrollable_where_legacy_writes_it() {
        let mut t = Text {
            kind: "DOMDynamicText".into(),
            name: Some("msg_txt".into()),
            width: Some(241.95),
            height: Some(16.0),
            include_outlines: Some(true),
            line_type: Some("multiline".into()),
            ..Default::default()
        };
        let mut f = Field::of(&t);
        f.selectable = false;
        f.border = true;
        f.scrollable = true;
        f.apply(&mut t);
        let e = t.to_xml();
        let names: Vec<&str> = e.attrs.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            names,
            [
                "name",
                "width",
                "height",
                "includeOutlines",
                "isSelectable",
                "scrollable",
                "border",
                "lineType"
            ]
        );
        f.kind = Kind::Static;
        f.apply(&mut t);
        assert_eq!(t.scrollable, None);
    }
}

#[cfg(test)]
mod vertical_tests {
    use super::*;

    /// Turning horizontal text vertical (right to left) keeps the box's right edge, as legacy 5.5
    /// did (a 33.55 px wide box became `left` -16.45, width 50); back to horizontal, `top` goes
    /// into the matrix.
    #[test]
    fn orientation_keeps_the_box_in_place() {
        let mut t = Text {
            kind: "DOMStaticText".into(),
            width: Some(33.55),
            height: Some(50.0),
            auto_expand: Some(true),
            ..Default::default()
        };
        crate::set_matrix(&mut t.matrix, [1.0, 0.0, 0.0, 1.0, 202.0, 52.0]);
        let mut f = Field::of(&t);
        assert_eq!(f.orientation, None);
        f.orientation = Some("vertical right to left".into());
        f.apply(&mut t);
        fit(
            &mut t,
            Measure {
                width: 50.0,
                height: 48.2,
            },
        );
        assert_eq!(t.orientation.as_deref(), Some("vertical right to left"));
        assert_eq!(
            (t.left, t.width, t.height),
            (Some(-16.45), Some(50.0), Some(48.2))
        );
        // A fixed-length column keeps its length.
        t.auto_expand = None;
        fit(
            &mut t,
            Measure {
                width: 76.0,
                height: 30.2,
            },
        );
        assert_eq!(
            (t.left, t.width, t.height),
            (Some(-42.45), Some(76.0), Some(48.2))
        );
        // Dynamic text isn't vertical.
        let mut d = Field::of(&t);
        d.kind = Kind::Dynamic;
        let mut u = t.clone();
        d.apply(&mut u);
        assert_eq!(u.orientation, None);
        // Back to horizontal: `top` moves into the matrix.
        t.top = Some(10.0);
        let mut h = Field::of(&t);
        h.orientation = None;
        h.apply(&mut t);
        assert_eq!((t.orientation.clone(), t.top), (None, None));
        let m = crate::element_matrix(&PageElement::Text(t.clone())).unwrap();
        assert_eq!((m[4], m[5]), (202.0, 62.0));
    }

    #[test]
    fn rotation_off_is_left_out() {
        let mut a = TextAttrs {
            rotation: Some(false),
            ..Default::default()
        };
        normalize(&mut a, &Field::default());
        assert_eq!(a.rotation, None);
    }
}
