//! A generic XML tree that keeps element, attribute and child order, plus text, CDATA,
//! comments and processing instructions, and a writer that reproduces the formatting of the
//! file it came from.
//!
//! Legacy 5.5 writes XFL XML in a few fixed styles (indent unit, line ending, declaration, trailing
//! newline), which differ by file and by legacy 5.5 version and platform. [`parse_document`]
//! detects the style; [`XmlDoc::to_bytes`] writes the tree back in it. Whitespace between elements
//! is not stored: the writer regenerates it from the style, so edited and new content gets the same
//! layout as the rest of the file.

use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
    CData(String),
    Comment(String),
    /// `<?target data?>` inside the document (outside the prolog).
    Pi(String),
}

#[derive(Debug, Clone, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
    /// Attributes as they were spelled in the file: (name, decoded value, raw text with quotes).
    /// The writer reuses the spelling while the value is unchanged, which keeps legacy 5.5's quote
    /// choice and its mix of literal and escaped line breaks.
    pub source_attrs: Vec<(String, String, String)>,
    /// When empty, written `<a></a>` instead of `<a/>` (as legacy 5.5 does for text elements such
    /// as `<characters>` and the `PublishSettings.xml` values).
    pub open_close: bool,
    /// Whitespace before `/>` in an empty element, as found in the file; `None` for new
    /// elements, which follow the style.
    pub slash_space: Option<bool>,
    /// Whitespace before each child and before the end tag, kept only where it differs from
    /// what the style would write (hand-edited files, `<motionObjectXML>` blobs on one line).
    /// Ignored once the number of children changes.
    pub layout: Option<Vec<String>>,
    /// Text children as spelled in the file: (decoded, raw). Reused while unchanged.
    pub source_text: Vec<(String, String)>,
}

impl PartialEq for Element {
    /// Content equality; how attributes were spelled in the source is not content.
    fn eq(&self, o: &Self) -> bool {
        self.name == o.name && self.attrs == o.attrs && self.children == o.children
    }
}

/// How a file is laid out, detected on parse.
#[derive(Debug, Clone, PartialEq)]
pub struct XmlStyle {
    pub bom: bool,
    /// Everything before the root element, verbatim (XML declaration, PIs, comments).
    pub prolog: String,
    /// One indentation step (`"     "`, `"  "`, `"\t"`); empty when the file is on one line.
    pub indent: String,
    /// Indentation seen before elements at each depth (index 0 = the root's children), where
    /// it differs from `indent` × (depth + 1). `PublishSettings.xml` does not indent the
    /// root's children but indents the levels below them.
    pub depth_indent: Vec<String>,
    /// `"\n"` or `"\r\n"`; empty when the file is on one line.
    pub newline: String,
    /// Everything after the root element's end tag, verbatim.
    pub epilog: String,
    /// `<a/>` (false) or `<a />` (true) for empty elements.
    pub space_before_slash: bool,
    /// Lay out edited `<Edge>` `edges` strings as legacy 5.5 does ([`wrap_edges`]); off for files
    /// of later versions, which wrap otherwise.
    pub wrap_edges: bool,
}

impl Default for XmlStyle {
    /// Legacy 5.5's style for `DOMDocument.xml` and library items.
    fn default() -> Self {
        Self {
            bom: false,
            prolog: String::new(),
            indent: "     ".into(),
            depth_indent: Vec::new(),
            newline: "\n".into(),
            epilog: String::new(),
            space_before_slash: false,
            wrap_edges: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct XmlDoc {
    pub root: Element,
    pub style: XmlStyle,
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Default::default()
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Sets an attribute, keeping its position if it exists, appending otherwise.
    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attrs.iter_mut().find(|(k, _)| k == name) {
            Some((_, v)) => *v = value,
            None => self.attrs.push((name.to_owned(), value)),
        }
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    /// The first child element named `name`.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    /// Child elements named `name`.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.elements().filter(move |e| e.name == name)
    }

    /// Follows a path of child element names.
    pub fn path(&self, names: &[&str]) -> Option<&Element> {
        names.iter().try_fold(self, |e, n| e.child(n))
    }

    /// Concatenated text and CDATA content of this element (not of descendants).
    pub fn text(&self) -> String {
        let mut s = String::new();
        for n in &self.children {
            match n {
                Node::Text(t) | Node::CData(t) => s.push_str(t),
                _ => {}
            }
        }
        s
    }

    /// Depth-first walk over this element and all descendants.
    pub fn walk(&self, f: &mut dyn FnMut(&Element)) {
        f(self);
        for e in self.elements() {
            e.walk(f);
        }
    }

    fn has_element_children(&self) -> bool {
        self.children
            .iter()
            .any(|n| matches!(n, Node::Element(_) | Node::Comment(_) | Node::Pi(_)))
    }
}

// ---------------------------------------------------------------------------------------
// Parsing

struct P<'a> {
    s: &'a str,
    i: usize,
}

impl P<'_> {
    fn rest(&self) -> &str {
        &self.s[self.i..]
    }
    fn starts(&self, t: &str) -> bool {
        self.rest().starts_with(t)
    }
    fn err<T>(&self, msg: &str) -> Result<T, String> {
        let line = self.s[..self.i].matches('\n').count() + 1;
        Err(format!("line {line}: {msg}"))
    }
    fn until(&mut self, end: &str) -> Result<&str, String> {
        match self.rest().find(end) {
            Some(n) => {
                let r = &self.s[self.i..self.i + n];
                self.i += n + end.len();
                Ok(r)
            }
            None => self.err(&format!("missing {end:?}")),
        }
    }
    fn skip_ws(&mut self) {
        let n = self.rest().len()
            - self
                .rest()
                .trim_start_matches([' ', '\t', '\r', '\n'])
                .len();
        self.i += n;
    }
    fn name(&mut self) -> Result<String, String> {
        let n = self
            .rest()
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '>' | '=' | '?'))
            .unwrap_or(self.rest().len());
        if n == 0 {
            return self.err("expected a name");
        }
        let r = self.rest()[..n].to_owned();
        self.i += n;
        Ok(r)
    }
}

/// Decodes entity and character references.
pub fn unescape(s: &str) -> Result<String, String> {
    if !s.contains('&') {
        return Ok(s.to_owned());
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after
            .find(';')
            .ok_or_else(|| format!("unterminated reference in {s:?}"))?;
        let name = &after[..end];
        match name {
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "amp" => out.push('&'),
            "apos" => out.push('\''),
            "quot" => out.push('"'),
            _ => {
                let n = name
                    .strip_prefix('#')
                    .ok_or_else(|| format!("unknown entity &{name};"))?;
                let v = match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16),
                    None => n.parse(),
                }
                .map_err(|_| format!("bad character reference &{name};"))?;
                out.push(char::from_u32(v).ok_or_else(|| format!("bad character &{name};"))?);
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Parses a whole document and returns its root element (style discarded).
pub fn parse(bytes: &[u8]) -> Result<Element, String> {
    parse_document(bytes).map(|d| d.root)
}

/// Parses a whole document and detects its layout.
pub fn parse_document(bytes: &[u8]) -> Result<XmlDoc, String> {
    let bom = bytes.starts_with(b"\xEF\xBB\xBF");
    let body = if bom { &bytes[3..] } else { bytes };
    let s = std::str::from_utf8(body).map_err(|e| format!("not UTF-8: {e}"))?;
    let mut p = P { s, i: 0 };
    // Prolog: declaration, PIs, comments, whitespace, DOCTYPE.
    loop {
        let before = p.i;
        p.skip_ws();
        if p.starts("<?") {
            p.until("?>")?;
        } else if p.starts("<!--") {
            p.until("-->")?;
        } else if p.starts("<!DOCTYPE") {
            p.until(">")?;
        } else {
            if p.i == before || p.starts("<") {
                break;
            }
            return p.err("text before the root element");
        }
    }
    let prolog = s[..p.i].to_owned();
    if !p.starts("<") {
        return p.err("no root element");
    }
    let mut style = XmlStyle {
        bom,
        prolog,
        indent: String::new(),
        depth_indent: Vec::new(),
        newline: String::new(),
        epilog: String::new(),
        space_before_slash: false,
        wrap_edges: true,
    };
    let mut detected = false;
    let mut root = parse_element(&mut p, &mut style, &mut detected, 0)?;
    style.epilog = p.rest().to_owned();
    let tail = style.epilog.trim_start();
    if !tail.is_empty() && !tail.starts_with("<!--") && !tail.starts_with("<?") {
        return Err("content after the root element".into());
    }
    // Indent unit: the step between the first two depths seen, else the first depth's indent.
    let d = &style.depth_indent;
    style.indent = match (d.first(), d.get(1)) {
        (Some(a), Some(b)) if b.len() > a.len() && b.starts_with(a.as_str()) => {
            b[a.len()..].to_owned()
        }
        (Some(a), _) => a.clone(),
        _ => String::new(),
    };
    let regular = style
        .depth_indent
        .iter()
        .enumerate()
        .all(|(i, s)| *s == style.indent.repeat(i + 1));
    if regular {
        style.depth_indent.clear();
    }
    normalize_layout(&mut root, &style, 0);
    Ok(XmlDoc { root, style })
}

/// How deep elements may nest: parsing, and all that walks the tree after it, takes stack for
/// each level. (The deepest of 2,056 documents has 37.)
const MAX_DEPTH: usize = 256;

fn parse_element(
    p: &mut P<'_>,
    style: &mut XmlStyle,
    detected: &mut bool,
    depth: usize,
) -> Result<Element, String> {
    if depth >= MAX_DEPTH {
        return p.err("elements nested too deep");
    }
    p.i += 1; // '<'
    let mut el = Element::new(p.name()?);
    loop {
        let ws_start = p.i;
        p.skip_ws();
        let had_ws = p.i > ws_start;
        if p.starts("/>") {
            if depth <= 2 && had_ws {
                style.space_before_slash = true;
            }
            el.slash_space = Some(had_ws);
            p.i += 2;
            return Ok(el);
        }
        if p.starts(">") {
            p.i += 1;
            break;
        }
        let key = p.name()?;
        p.skip_ws();
        if !p.starts("=") {
            return p.err(&format!("attribute {key} has no value"));
        }
        p.i += 1;
        p.skip_ws();
        let q = p.rest().chars().next().filter(|c| *c == '"' || *c == '\'');
        let Some(q) = q else {
            return p.err("unquoted attribute value");
        };
        p.i += 1;
        let raw = p.until(if q == '"' { "\"" } else { "'" })?;
        let value = unescape(raw)?;
        el.source_attrs
            .push((key.clone(), value.clone(), format!("{q}{raw}{q}")));
        el.attrs.push((key, value));
    }
    // Content.
    loop {
        if p.starts("</") {
            p.i += 2;
            let name = p.name()?;
            if name != el.name {
                return p.err(&format!("</{name}> closes <{}>", el.name));
            }
            p.skip_ws();
            if !p.starts(">") {
                return p.err("bad end tag");
            }
            p.i += 1;
            el.open_close = el.children.is_empty();
            break;
        }
        if p.rest().is_empty() {
            return p.err(&format!("<{}> is not closed", el.name));
        }
        if p.starts("<![CDATA[") {
            p.i += 9;
            let t = p.until("]]>")?.to_owned();
            el.children.push(Node::CData(t));
        } else if p.starts("<!--") {
            p.i += 4;
            let t = p.until("-->")?.to_owned();
            el.children.push(Node::Comment(t));
        } else if p.starts("<?") {
            p.i += 2;
            let t = p.until("?>")?.to_owned();
            el.children.push(Node::Pi(t));
        } else if p.starts("<") {
            let child = parse_element(p, style, detected, depth + 1)?;
            el.children.push(Node::Element(child));
        } else {
            let n = p.rest().find('<').unwrap_or(p.rest().len());
            let s = p.s;
            let raw = &s[p.i..p.i + n];
            p.i += n;
            if raw.trim().is_empty() && raw.contains('\n') && p.starts("<") && !p.starts("</") {
                // Whitespace before a child element: the line break and this depth's indent.
                let nl = raw.rfind('\n').unwrap();
                if !*detected {
                    style.newline = if raw[..nl].ends_with('\r') {
                        "\r\n".into()
                    } else {
                        "\n".into()
                    };
                    *detected = true;
                }
                if style.depth_indent.len() == depth {
                    style.depth_indent.push(raw[nl + 1..].to_owned());
                }
            }
            let text = unescape(raw)?;
            if raw.contains('&') {
                el.source_text.push((text.clone(), raw.to_owned()));
            }
            el.children.push(Node::Text(text));
        }
    }
    // Whitespace between elements is layout, not content: drop it when there is markup, but
    // remember it (normalize_layout drops the record when it matches the style).
    if el.has_element_children() {
        let mut layout = Vec::new();
        let mut pending = String::new();
        let mut kept = Vec::new();
        for n in std::mem::take(&mut el.children) {
            match n {
                Node::Text(t) if t.trim().is_empty() => pending.push_str(&t),
                n => {
                    layout.push(std::mem::take(&mut pending));
                    kept.push(n);
                }
            }
        }
        layout.push(pending);
        el.children = kept;
        el.layout = Some(layout);
    }
    Ok(el)
}

// ---------------------------------------------------------------------------------------
// Writing

pub fn escape_attr(s: &str, out: &mut String) {
    escape_attr_in(s, '"', out);
}

/// Escapes an attribute value quoted with `quote`.
pub fn escape_attr_in(s: &str, quote: char, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quote == '"' => out.push_str("&quot;"),
            '\'' if quote == '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\t' => out.push_str("&#x9;"),
            c => out.push(c),
        }
    }
}

pub fn escape_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
}

impl XmlDoc {
    pub fn new(root: Element) -> Self {
        Self {
            root,
            style: XmlStyle::default(),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let st = &self.style;
        let mut out = String::new();
        out.push_str(&st.prolog);
        EDGES_WRAPPED.with(|w| w.set(false));
        write_element(&self.root, st, 0, &mut out);
        out.push_str(&st.epilog);
        let mut b = Vec::with_capacity(out.len() + 3);
        if st.bom {
            b.extend_from_slice(b"\xEF\xBB\xBF");
        }
        b.extend_from_slice(out.as_bytes());
        b
    }
}

thread_local! {
    /// Whether an `<Edge>`'s `edges` string written so far in this file was wrapped.
    static EDGES_WRAPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// An `edges` string laid out as legacy 5.5 writes it (corpus: all 7,511 line breaks of 4,242
/// wrapped strings): a line break goes before the first space, `!`, `[`, `|` or `]` at 233 or more
/// characters into the line (a space keeps its place at the next line's start), and once a string
/// in the file has wrapped, every later one starts with a line break.
/// Returns the text and whether it wrapped inside.
pub fn wrap_edges(s: &str, newline: &str, lead: bool) -> (String, bool) {
    let mut out = String::with_capacity(s.len() + 16);
    if lead {
        out.push_str(newline);
    }
    let (mut col, mut wrapped) = (0usize, false);
    for c in s.chars() {
        if col >= 233 && matches!(c, ' ' | '!' | '[' | '|' | ']') {
            out.push_str(newline);
            col = 0;
            wrapped = true;
        }
        out.push(c);
        col += 1;
    }
    (out, wrapped)
}

fn write_element(e: &Element, st: &XmlStyle, depth: usize, out: &mut String) {
    out.push('<');
    out.push_str(&e.name);
    for (k, v) in &e.attrs {
        let _ = write!(out, " {k}=");
        let source = e.source_attrs.iter().find(|(sk, sv, _)| sk == k && sv == v);
        if e.name == "Edge" && k == "edges" {
            let was = EDGES_WRAPPED.with(|w| w.get());
            // A string without line breaks (edited, or never wrapped) is wrapped as legacy 5.5
            // would, with literal line breaks (all 399 XFL files of the corpus: none kept unwrapped
            // that this would wrap).
            if st.wrap_edges && !v.is_empty() && !v.contains('\n') {
                let nl = if st.newline.is_empty() {
                    "\n"
                } else {
                    &st.newline
                };
                let (text, wrapped) = wrap_edges(v, nl, was);
                EDGES_WRAPPED.with(|w| w.set(was || wrapped));
                out.push('"');
                for c in text.chars() {
                    match c {
                        '\n' | '\r' => out.push(c),
                        c => escape_attr(c.encode_utf8(&mut [0; 4]), out),
                    }
                }
                out.push('"');
                continue;
            }
            if v.trim_start().contains('\n') {
                EDGES_WRAPPED.with(|w| w.set(true));
            }
        }
        match source {
            Some((_, _, raw)) => out.push_str(raw),
            None if v.contains('"') && !v.contains('\'') => {
                // Legacy 5.5's choice: single quotes when the value contains double quotes.
                out.push('\'');
                escape_attr_in(v, '\'', out);
                out.push('\'');
            }
            None => {
                out.push('"');
                escape_attr(v, out);
                out.push('"');
            }
        }
    }
    if e.children.is_empty() && e.open_close {
        out.push_str("></");
        out.push_str(&e.name);
        out.push('>');
        return;
    }
    if e.children.is_empty() {
        out.push_str(if e.slash_space.unwrap_or(st.space_before_slash) {
            " />"
        } else {
            "/>"
        });
        return;
    }
    out.push('>');
    if e.has_element_children() {
        let layout = e
            .layout
            .as_ref()
            .filter(|l| l.len() == e.children.len() + 1);
        for (i, c) in e.children.iter().enumerate() {
            match layout {
                Some(l) => out.push_str(&l[i]),
                None => {
                    out.push_str(&st.newline);
                    push_indent(st, depth, out);
                }
            }
            write_node_in(e, c, st, depth + 1, out);
        }
        match layout {
            Some(l) => out.push_str(&l[e.children.len()]),
            None => {
                out.push_str(&st.newline);
                if depth > 0 {
                    push_indent(st, depth - 1, out);
                }
            }
        }
    } else {
        for c in &e.children {
            write_node_in(e, c, st, depth + 1, out);
        }
    }
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

/// The whitespace the style writes around the children of an element at `depth`.
fn styled_layout(st: &XmlStyle, depth: usize, n: usize) -> Vec<String> {
    let mut before = st.newline.clone();
    push_indent(st, depth, &mut before);
    let mut end = st.newline.clone();
    if depth > 0 {
        push_indent(st, depth - 1, &mut end);
    }
    let mut v = vec![before; n];
    v.push(end);
    v
}

fn normalize_layout(e: &mut Element, st: &XmlStyle, depth: usize) {
    if let Some(l) = &e.layout
        && *l == styled_layout(st, depth, e.children.len())
    {
        e.layout = None;
    }
    for c in &mut e.children {
        if let Node::Element(c) = c {
            normalize_layout(c, st, depth + 1);
        }
    }
}

/// Indentation before an element at `depth` (0 = the root's children).
fn push_indent(st: &XmlStyle, depth: usize, out: &mut String) {
    match st.depth_indent.get(depth) {
        Some(s) => out.push_str(s),
        None => {
            // Past the depths seen: continue from the deepest one in steps of `indent`.
            let (base, from) = match st.depth_indent.last() {
                Some(s) => (s.as_str(), st.depth_indent.len() - 1),
                None => ("", usize::MAX),
            };
            if from == usize::MAX {
                for _ in 0..=depth {
                    out.push_str(&st.indent);
                }
            } else {
                out.push_str(base);
                for _ in from..depth {
                    out.push_str(&st.indent);
                }
            }
        }
    }
}

fn write_node_in(parent: &Element, n: &Node, st: &XmlStyle, depth: usize, out: &mut String) {
    if let Node::Text(t) = n
        && let Some((_, raw)) = parent.source_text.iter().find(|(d, _)| d == t)
    {
        out.push_str(raw);
        return;
    }
    write_node(n, st, depth, out);
}

fn write_node(n: &Node, st: &XmlStyle, depth: usize, out: &mut String) {
    match n {
        Node::Element(e) => write_element(e, st, depth, out),
        Node::Text(t) => escape_text(t, out),
        Node::CData(t) => {
            out.push_str("<![CDATA[");
            out.push_str(t);
            out.push_str("]]>");
        }
        Node::Comment(t) => {
            out.push_str("<!--");
            out.push_str(t);
            out.push_str("-->");
        }
        Node::Pi(t) => {
            out.push_str("<?");
            out.push_str(t);
            out.push_str("?>");
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn keeps_order_cdata_and_entities() {
        let x = br#"<?xml version="1.0"?><a z="1" b="&lt;2"><c/>t&amp;x<![CDATA[if (a<b) {}]]><!--n--></a>"#;
        let e = parse(x).unwrap();
        assert_eq!(
            e.attrs,
            vec![("z".into(), "1".into()), ("b".into(), "<2".into())]
        );
        assert_eq!(e.child("c").unwrap().name, "c");
        assert_eq!(e.text(), "t&xif (a<b) {}");
    }

    #[test]
    fn round_trips_legacy_style() {
        let x = "<DOMDocument a=\"1\">\n     <timelines>\n          <DOMTimeline name=\"S &amp; 1\"/>\n     </timelines>\n     <x><![CDATA[a\rb]]></x>\n     <c>t</c>\n</DOMDocument>";
        let d = parse_document(x.as_bytes()).unwrap();
        assert_eq!(d.style.indent, "     ");
        assert_eq!(String::from_utf8(d.to_bytes()).unwrap(), x);
    }

    #[test]
    fn round_trips_crlf_two_space() {
        let x = "<?xml version=\"1.0\"?>\r\n<a>\r\n  <b c=\"&quot;\" />\r\n</a>\r\n";
        let d = parse_document(x.as_bytes()).unwrap();
        assert_eq!(d.style.newline, "\r\n");
        assert_eq!(String::from_utf8(d.to_bytes()).unwrap(), x);
    }
}
