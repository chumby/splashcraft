//! The Behaviors panel's behaviors (ActionScript 2.0 documents), as legacy 5.5 keeps them: a
//! behavior is only text in a button or movie clip instance's script (in an `on (event) { … }`
//! handler) or a frame's script, from its marker comment (`//Movieclip GotoAndPlay Behavior`) to
//! `//End Behavior`; the panel reads them back from the script.
//!
//! A behavior definition is an XML file (`<flash_behavior><behavior_definition category
//! name class defaultEvent>`): its properties (`id`, `default`), an XMLUI dialog for them, and
//! the ActionScript with `$id$` placeholders.
//!
//! Scripts are edited as legacy 5.5 writes them: lines joined by CR. A new handler is the script,
//! CR, `on (release) {`, CR, the behavior's text (its CDATA as it is, starting and ending with LF),
//! CR, `}`. A behavior added to a handler that is there goes first in it; the handler is written
//! again from its behaviors (each from its marker's tab to the end of its `//End Behavior` line),
//! joined by CR.

use ide_xfl::xml::{Element, Node};

/// A behavior definition.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Definition {
    pub category: String,
    pub name: String,
    /// What it can be added to (`frame`, `movieclip`, `button`, `video`…); empty: anything.
    pub class: Vec<String>,
    /// The event a new one starts with ("On Release" unless the definition says).
    pub default_event: Option<String>,
    /// Screen documents only (left out of the menu elsewhere).
    pub screen_only: bool,
    /// Properties: id and default value.
    pub properties: Vec<(String, Option<String>)>,
    /// Ids of controls whose value goes in as a string literal (`literal="true"`).
    pub literal: Vec<String>,
    /// The dialog's XML (an XMLUI `<dialog>`), if it has one.
    pub dialog: Option<String>,
    /// The ActionScript, `$id$` for each property.
    pub actionscript: String,
}

fn attr<'a>(e: &'a Element, k: &str) -> Option<&'a str> {
    e.attrs
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(k))
        .map(|(_, v)| v.as_str())
}

fn elements(e: &Element) -> impl Iterator<Item = &Element> {
    e.children.iter().filter_map(|n| match n {
        Node::Element(c) => Some(c),
        _ => None,
    })
}

fn walk<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
    out.push(e);
    for c in elements(e) {
        walk(c, out);
    }
}

/// Parses a behavior definition file (`None` if it isn't one).
pub fn parse_definition(xml: &str) -> Option<Definition> {
    let xml = xml.trim_start_matches('\u{feff}');
    let root = ide_xfl::xml::parse(xml.as_bytes()).ok()?;
    let mut all = Vec::new();
    walk(&root, &mut all);
    let def = all
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case("behavior_definition"))?;
    let mut d = Definition {
        category: attr(def, "category").unwrap_or_default().trim().to_owned(),
        name: attr(def, "name").unwrap_or_default().trim().to_owned(),
        class: attr(def, "class")
            .unwrap_or_default()
            .split(',')
            .map(|c| c.trim().to_ascii_lowercase())
            .filter(|c| !c.is_empty())
            .collect(),
        default_event: attr(def, "defaultEvent").map(str::to_owned),
        screen_only: attr(def, "screenModeOnly").is_some_and(|v| v.eq_ignore_ascii_case("true")),
        ..Default::default()
    };
    let mut inner = Vec::new();
    walk(def, &mut inner);
    for e in inner {
        match e.name.to_ascii_lowercase().as_str() {
            "property" => {
                if let Some(id) = attr(e, "id") {
                    d.properties
                        .push((id.to_owned(), attr(e, "default").map(str::to_owned)));
                }
            }
            "actionscript" => {
                d.actionscript = e
                    .children
                    .iter()
                    .filter_map(|n| match n {
                        Node::CData(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect();
            }
            _ => {
                if attr(e, "literal").is_some_and(|v| v.eq_ignore_ascii_case("true"))
                    && let Some(id) = attr(e, "id")
                {
                    d.literal.push(id.to_owned());
                }
            }
        }
    }
    // The dialog: the source text of the definition's `<dialog>` element.
    if let Some(a) = xml.find("<dialog")
        && let Some(b) = xml[a..].find("</dialog>")
    {
        d.dialog = Some(xml[a..a + b + "</dialog>".len()].to_owned());
    }
    (!d.name.is_empty()).then_some(d)
}

impl Definition {
    /// Its marker: the first comment line of its ActionScript (`//X Behavior`).
    pub fn marker(&self) -> Option<String> {
        self.actionscript
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .filter(|l| l.starts_with("//"))
            .map(str::to_owned)
    }

    /// Whether it can be added to `what` (`frame`, `movieclip`, `button`).
    pub fn applies_to(&self, what: &str) -> bool {
        self.class.is_empty() || self.class.iter().any(|c| c == what)
    }

    /// The ActionScript with each property's value in place (`values` by id; a missing one
    /// takes its default). Literal values go in quoted, unless they already are.
    pub fn expand(&self, values: &dyn Fn(&str) -> Option<String>) -> String {
        let mut out = self.actionscript.clone();
        for (id, default) in &self.properties {
            let v = values(id).or_else(|| default.clone()).unwrap_or_default();
            let v = if self.literal.iter().any(|l| l == id) {
                literal(&v)
            } else {
                v
            };
            out = out.replace(&format!("${id}$"), &v);
        }
        out
    }
}

/// `v` as an ActionScript string literal (kept as it is when already quoted).
pub fn literal(v: &str) -> String {
    let t = v.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        return t.to_owned();
    }
    let mut s = String::from("\"");
    for c in v.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// SplashCraft's own behaviors (`crates/ide-command/behaviors`), for a settings folder
/// without a Behaviors folder.
pub const BUILT_IN: &[&str] = &[
    include_str!("../behaviors/mc_goto_play.xml"),
    include_str!("../behaviors/mc_goto_stop.xml"),
    include_str!("../behaviors/mc_drag.xml"),
    include_str!("../behaviors/mc_drop.xml"),
    include_str!("../behaviors/mc_front.xml"),
    include_str!("../behaviors/mc_load.xml"),
    include_str!("../behaviors/mc_unload.xml"),
    include_str!("../behaviors/web_page.xml"),
    include_str!("../behaviors/snd_stop_all.xml"),
    include_str!("../behaviors/proj_full.xml"),
];

/// The built-in definitions.
pub fn built_in() -> Vec<Definition> {
    BUILT_IN
        .iter()
        .filter_map(|x| parse_definition(x))
        .collect()
}

/// The instance events the panel offers: its label and the handler's event.
pub const EVENTS: &[(&str, &str)] = &[
    ("On Drag Out", "dragOut"),
    ("On Drag Over", "dragOver"),
    ("On Key Press", "keyPress"),
    ("On Press", "press"),
    ("On Release", "release"),
    ("On Release Outside", "releaseOutside"),
    ("On Roll Out", "rollOut"),
    ("On Roll Over", "rollOver"),
];

/// The handler event for a label ("On Release" → `release`).
pub fn event_of(label: &str) -> Option<&'static str> {
    EVENTS
        .iter()
        .find(|(l, _)| l.eq_ignore_ascii_case(label))
        .map(|e| e.1)
}

/// The label for a handler event (`keyPress "a"`: On Key Press).
pub fn label_of(event: &str) -> String {
    if is_key_press(event) {
        return "On Key Press".into();
    }
    EVENTS
        .iter()
        .find(|(_, e)| e.eq_ignore_ascii_case(event))
        .map_or_else(|| format!("On {event}"), |e| e.0.to_owned())
}

/// Whether a handler event is a key press (`keyPress "a"`).
pub fn is_key_press(event: &str) -> bool {
    event
        .get(..8)
        .is_some_and(|w| w.eq_ignore_ascii_case("keyPress"))
}

/// The handler event for a key press, as legacy 5.5's Keypress dialog writes it: a character as
/// itself, a named key between U+2039 and U+203A (`‹Left›`; its own compiler then reports "Invalid
/// key code").
pub fn key_press_event(key: &str) -> String {
    format!("keyPress \"{key}\"")
}

/// The named keys of `keyPress`, as the Keypress dialog shows and writes them.
pub const KEY_NAMES: &[&str] = &[
    "Left",
    "Right",
    "Home",
    "End",
    "Insert",
    "Delete",
    "Backspace",
    "Enter",
    "Up",
    "Down",
    "PageUp",
    "PageDown",
    "Tab",
    "Escape",
    "Space",
];

/// A named key as the Keypress dialog writes it (`Left` → `‹Left›`).
pub fn key_name(name: &str) -> String {
    format!("\u{2039}{name}\u{203A}")
}

/// A behavior found in a script.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The handler's event (`release`); `None` outside a handler (a frame's).
    pub event: Option<String>,
    /// The marker comment (`//Movieclip GotoAndPlay Behavior`).
    pub marker: String,
    /// Its text: byte range in the script, from its marker line's start to the end of its
    /// `//End Behavior` line (its LF included).
    pub range: (usize, usize),
    /// The handler it is in: byte range of `on (…) {` through its `}`.
    pub handler: Option<(usize, usize)>,
}

fn is_nl(b: u8) -> bool {
    b == b'\r' || b == b'\n'
}

/// The start of the line holding byte `i`, and the end of it (after its line break: CR,
/// LF or CRLF).
fn line_bounds(s: &str, i: usize) -> (usize, usize) {
    let b = s.as_bytes();
    let start = s[..i].rfind(['\r', '\n']).map_or(0, |k| k + 1);
    let mut end = s[i..].find(['\r', '\n']).map_or(s.len(), |k| i + k);
    if end < s.len() {
        end += if b[end] == b'\r' && b.get(end + 1) == Some(&b'\n') {
            2
        } else {
            1
        };
    }
    (start, end)
}

/// The `on (…) {` handlers of a script: event, and the byte range from `on` to its `}`.
fn handlers(s: &str) -> Vec<(String, (usize, usize))> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(k) = s[i..].find("on") {
        let at = i + k;
        i = at + 2;
        let word_start = at == 0 || !(b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_');
        if !word_start {
            continue;
        }
        let rest = &s[at + 2..];
        let t = rest.trim_start();
        if !t.starts_with('(') {
            continue;
        }
        let open = at + 2 + (rest.len() - t.len());
        let Some(close) = s[open..].find(')') else {
            continue;
        };
        let event = s[open + 1..open + close].trim().to_owned();
        let after = &s[open + close + 1..];
        let a = after.trim_start();
        if !a.starts_with('{') {
            continue;
        }
        let brace = open + close + 1 + (after.len() - a.len());
        // The matching `}` (strings and comments aside).
        let mut depth = 0i32;
        let mut j = brace;
        let mut end = None;
        while j < b.len() {
            match b[j] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j + 1);
                        break;
                    }
                }
                b'/' if b.get(j + 1) == Some(&b'/') => {
                    while j < b.len() && !is_nl(b[j]) {
                        j += 1;
                    }
                    continue;
                }
                q @ (b'"' | b'\'') => {
                    j += 1;
                    while j < b.len() && b[j] != q && !is_nl(b[j]) {
                        if b[j] == b'\\' {
                            j += 1;
                        }
                        j += 1;
                    }
                }
                _ => {}
            }
            j += 1;
        }
        let Some(end) = end else { break };
        out.push((event, (at, end)));
        i = end;
    }
    out
}

/// The behaviors in a script, in order.
pub fn parse(s: &str) -> Vec<Found> {
    let hs = handlers(s);
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(k) = s[i..].find("//") {
        let at = i + k;
        let (ls, le) = line_bounds(s, at);
        i = le.max(at + 2);
        let line = s[ls..le].trim();
        if !line.ends_with(" Behavior") || line == "//End Behavior" || !s[ls..at].trim().is_empty()
        {
            continue;
        }
        let handler = hs.iter().find(|(_, (a, b))| *a < at && at < *b);
        let limit = handler.map_or(s.len(), |h| h.1.1 - 1);
        // To the end of its `//End Behavior` line, else to the next behavior or the end of
        // its handler.
        let mut end = limit;
        let mut j = le;
        while j < limit {
            let (a, b) = line_bounds(s, j);
            let l = s[a..b.min(limit)].trim();
            if l == "//End Behavior" {
                end = b.min(limit);
                break;
            }
            if l.starts_with("//") && l.ends_with(" Behavior") && j > le {
                end = a;
                break;
            }
            j = b.max(j + 1);
        }
        out.push(Found {
            event: handler.map(|h| h.0.clone()),
            marker: line.to_owned(),
            range: (ls, end),
            handler: handler.map(|h| h.1),
        });
        i = end.max(i);
    }
    out
}

/// The handler `on (event) {` holding `behaviors` (each one's text), as legacy 5.5 writes it.
fn handler_text(event: &str, behaviors: &[String]) -> String {
    format!("on ({event}) {{\r{}\r}}", behaviors.join("\r"))
}

/// `script` with `text` (a behavior's expanded ActionScript) added: in the handler for
/// `event` (first in it), or a new handler at the end; `None` (a frame): at the end.
pub fn add(script: &str, event: Option<&str>, text: &str) -> String {
    let Some(event) = event else {
        return format!("{script}{text}");
    };
    let found = parse(script);
    let h = handlers(script)
        .into_iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(event));
    match h {
        Some((e, (a, b))) => {
            let mut texts = vec![text.to_owned()];
            texts.extend(
                found
                    .iter()
                    .filter(|f| f.handler == Some((a, b)))
                    .map(|f| script[f.range.0..f.range.1].to_owned()),
            );
            format!(
                "{}{}{}",
                &script[..a],
                handler_text(&e, &texts),
                &script[b..]
            )
        }
        None => format!("{script}\r{}", handler_text(event, &[text.to_owned()])),
    }
}

/// `script` without behavior `f` (its handler, too, when it was the last in it). A script left with
/// only line breaks becomes empty, as in legacy 5.5.
pub fn remove(script: &str, f: &Found) -> String {
    let out = remove_kept(script, f);
    if out.trim().is_empty() {
        String::new()
    } else {
        out
    }
}

fn remove_kept(script: &str, f: &Found) -> String {
    match f.handler {
        Some((a, b)) => {
            let others: Vec<String> = parse(script)
                .iter()
                .filter(|g| g.handler == f.handler && g.range != f.range)
                .map(|g| script[g.range.0..g.range.1].to_owned())
                .collect();
            if others.is_empty() {
                format!("{}{}", &script[..a], &script[b..])
            } else {
                let e = f.event.clone().unwrap_or_default();
                format!(
                    "{}{}{}",
                    &script[..a],
                    handler_text(&e, &others),
                    &script[b..]
                )
            }
        }
        None => format!("{}{}", &script[..f.range.0], &script[f.range.1..]),
    }
}

/// `script` with behavior `f` moved to the handler for `event`.
pub fn set_event(script: &str, f: &Found, event: &str) -> String {
    if f.event
        .as_deref()
        .is_some_and(|e| e.eq_ignore_ascii_case(event))
    {
        return script.to_owned();
    }
    if let Some(out) = regenerate(script, f, event) {
        return out;
    }
    let text = script[f.range.0..f.range.1].to_owned();
    let without = remove(script, f);
    add(&without, Some(event), &text)
}

/// Changing an event, legacy 5.5 writes the whole script again from its list of behaviors: a line
/// break, then a handler per event in the order of each event's first behavior, separated by line
/// breaks; each `on (event) {` CR, every behavior followed by a CR, then CR `}`. Doing it again
/// changes nothing. Only for scripts of behaviors alone (other code: `None`).
fn regenerate(script: &str, f: &Found, event: &str) -> Option<String> {
    let found = parse(script);
    let hs = handlers(script);
    // Nothing outside the handlers, nothing in them but behaviors.
    let mut rest = script.to_owned();
    for g in found.iter().rev() {
        g.handler?;
        rest.replace_range(g.range.0..g.range.1, "");
    }
    let mut shell = String::new();
    let mut at = 0;
    for (_, (a, b)) in &hs {
        shell.push_str(&script[at..*a]);
        at = *b;
    }
    shell.push_str(&script[at..]);
    if !shell.trim().is_empty() {
        return None;
    }
    for (e, (a, b)) in &hs {
        let mut body = script[*a..*b].to_owned();
        for g in found.iter().rev().filter(|g| g.handler == Some((*a, *b))) {
            body.replace_range(g.range.0 - a..g.range.1 - a, "");
        }
        let inner = body.find('{').map(|k| &body[k + 1..body.len() - 1])?;
        if !inner.trim().is_empty() || e.is_empty() {
            return None;
        }
    }
    let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
    for g in &found {
        let ev = if g.range == f.range {
            event.to_owned()
        } else {
            g.event.clone()?
        };
        let text = &script[g.range.0..g.range.1];
        match groups.iter_mut().find(|(e, _)| e.eq_ignore_ascii_case(&ev)) {
            Some((_, v)) => v.push(text),
            None => groups.push((ev, vec![text])),
        }
    }
    let handlers: Vec<String> = groups
        .iter()
        .map(|(e, texts)| {
            let body: String = texts.iter().map(|t| format!("{t}\r")).collect();
            format!("on ({e}) {{\r{body}\r}}")
        })
        .collect();
    Some(format!("\r{}", handlers.join("\r")))
}

/// `script` with behaviors `i` and `j` (indices in [`parse`]'s list, in the same handler, or
/// both outside handlers) swapped.
pub fn swap(script: &str, i: usize, j: usize) -> Option<String> {
    let fs = parse(script);
    let (a, b) = (fs.get(i.min(j))?, fs.get(i.max(j))?);
    if a.handler != b.handler || a.range.1 > b.range.0 {
        return None;
    }
    let ta = &script[a.range.0..a.range.1];
    let tb = &script[b.range.0..b.range.1];
    Some(format!(
        "{}{}{}{}{}",
        &script[..a.range.0],
        tb,
        &script[a.range.1..b.range.0],
        ta,
        &script[b.range.1..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOTO: &str = "\n\t//Movieclip GotoAndPlay Behavior\n\t$target$.gotoAndPlay($frame$);\n\t//End Behavior\n";
    const FRONT: &str = "\n\t//Bring to Front Behavior\n\tmx.behaviors.DepthControl.bringToFront($target$);\n\t//End Behavior\n";

    fn def(script: &str) -> Definition {
        Definition {
            name: "x".into(),
            properties: vec![
                ("target".into(), Some("this".into())),
                ("frame".into(), Some("1".into())),
            ],
            literal: vec!["frame".into()],
            actionscript: script.into(),
            ..Default::default()
        }
    }

    /// The scripts legacy 5.5 saved.
    #[test]
    fn adding_as_legacy() {
        let goto = def(GOTO).expand(&|_| None);
        let one = add("", Some("release"), &goto);
        assert_eq!(
            one,
            "\ron (release) {\r\n\t//Movieclip GotoAndPlay Behavior\n\tthis.gotoAndPlay(\"1\");\n\t//End Behavior\n\r}"
        );
        let front = def(FRONT).expand(&|_| None);
        let two = add(&one, Some("release"), &front);
        assert_eq!(
            two,
            "\ron (release) {\r\n\t//Bring to Front Behavior\n\tmx.behaviors.DepthControl.bringToFront(this);\n\t//End Behavior\n\r\t//Movieclip GotoAndPlay Behavior\n\tthis.gotoAndPlay(\"1\");\n\t//End Behavior\n\r}"
        );
        let fs = parse(&two);
        assert_eq!(fs.len(), 2);
        assert_eq!(fs[0].marker, "//Bring to Front Behavior");
        assert_eq!(fs[1].event.as_deref(), Some("release"));
        // A frame's: the text at the end of its script.
        assert_eq!(add("stop();", None, &goto), format!("stop();{goto}"));
        assert_eq!(parse(&format!("stop();{goto}"))[0].event, None);
    }

    #[test]
    fn removing_moving_and_swapping() {
        let goto = def(GOTO).expand(&|_| None);
        let front = def(FRONT).expand(&|_| None);
        let two = add(&add("", Some("release"), &goto), Some("release"), &front);
        let fs = parse(&two);
        // To another event: its own handler after the first.
        let moved = set_event(&two, &fs[1], "press");
        let ms = parse(&moved);
        assert_eq!(ms.len(), 2);
        assert_eq!(ms[0].event.as_deref(), Some("release"));
        assert_eq!(ms[1].event.as_deref(), Some("press"));
        assert!(moved.contains("on (press) {"));
        // The last one in its handler goes with it.
        let gone = remove(&moved, &ms[0]);
        assert!(!gone.contains("release"));
        assert_eq!(parse(&gone).len(), 1);
        // Swapped in their handler.
        let sw = swap(&two, 0, 1).unwrap();
        let ss = parse(&sw);
        assert_eq!(ss[0].marker, "//Movieclip GotoAndPlay Behavior");
        assert_eq!(ss[1].marker, "//Bring to Front Behavior");
    }

    /// An event change writes the script again (kp1's saved bytes), a second change adds nothing,
    /// the last delete empties the script.
    #[test]
    fn event_changes_as_legacy() {
        const BACK: &str = "\n\t//Send to Back Behavior\n\tmx.behaviors.DepthControl.sendToBack($target$);\n\t//End Behavior\n";
        let front = def(FRONT).expand(&|_| None);
        let one = add("", Some("release"), &front);
        let kp1 = set_event(&one, &parse(&one)[0], &key_press_event(&key_name("Left")));
        assert_eq!(
            kp1,
            "\ron (keyPress \"\u{2039}Left\u{203A}\") {\r\t//Bring to Front Behavior\n\tmx.behaviors.DepthControl.bringToFront(this);\n\t//End Behavior\n\r\r}"
        );
        assert_eq!(
            label_of(&parse(&kp1)[0].event.clone().unwrap()),
            "On Key Press"
        );
        // Two in one handler; the first to On Key Press "a": handlers in list order.
        let back = def(BACK).expand(&|_| None);
        let two = add(&one, Some("release"), &back);
        let changed = set_event(&two, &parse(&two)[0], &key_press_event("a"));
        let b = "\t//Send to Back Behavior\n\tmx.behaviors.DepthControl.sendToBack(this);\n\t//End Behavior\n";
        let f = "\t//Bring to Front Behavior\n\tmx.behaviors.DepthControl.bringToFront(this);\n\t//End Behavior\n";
        assert_eq!(
            changed,
            format!("\ron (keyPress \"a\") {{\r{b}\r\r}}\ron (release) {{\r{f}\r\r}}")
        );
        // The second to On Press: the same line breaks.
        let pressed = set_event(&changed, &parse(&changed)[1], "press");
        assert_eq!(pressed, changed.replace("(release)", "(press)"));
        // Deleting the first handler's only behavior cuts the handler alone...
        let cut = remove(&pressed, &parse(&pressed)[0]);
        assert_eq!(cut, format!("\r\ron (press) {{\r{f}\r\r}}"));
        // ...and the last one leaves an empty script.
        assert_eq!(remove(&cut, &parse(&cut)[0]), "");
        // Other code in the script: moved as before, the code kept.
        let mixed = format!("stop();{two}");
        let m = set_event(&mixed, &parse(&mixed)[0], "press");
        assert!(m.starts_with("stop();") && m.contains("on (press) {"));
    }

    #[test]
    fn built_ins_parse() {
        let ds = built_in();
        assert_eq!(ds.len(), BUILT_IN.len());
        for d in &ds {
            let m = d.marker().unwrap();
            assert!(m.ends_with(" Behavior"), "{m}");
            // Every placeholder is a property.
            let text = d.expand(&|_| None);
            assert!(!text.contains('$'), "{}: {text}", d.name);
            assert_eq!(parse(&add("", Some("release"), &text)).len(), 1);
        }
    }

    #[test]
    fn literals() {
        assert_eq!(literal("1"), "\"1\"");
        assert_eq!(literal("\"_self\""), "\"_self\"");
        assert_eq!(literal("a\"b"), "\"a\\\"b\"");
    }

    #[test]
    fn definitions_parse() {
        let xml = r#"<?xml version="1.0"?>
<flash_behavior version="1.0">
  <behavior_definition dialogID="d" category="Movieclip" name="Goto and Play" class="movieclip, button" defaultEvent="On Press">
    <properties><property id="target" default="this"/><property id="frame" default="1"/></properties>
    <dialog id="d" title="T" buttons="accept, cancel"><vbox><textbox literal="true" id="frame"/></vbox></dialog>
    <actionscript><![CDATA[
	//Movieclip GotoAndPlay Behavior
	$target$.gotoAndPlay($frame$);
	//End Behavior
]]></actionscript>
  </behavior_definition>
</flash_behavior>"#;
        let d = parse_definition(xml).unwrap();
        assert_eq!(
            (d.category.as_str(), d.name.as_str()),
            ("Movieclip", "Goto and Play")
        );
        assert_eq!(d.class, ["movieclip", "button"]);
        assert_eq!(d.default_event.as_deref(), Some("On Press"));
        assert_eq!(d.literal, ["frame"]);
        assert_eq!(
            d.marker().as_deref(),
            Some("//Movieclip GotoAndPlay Behavior")
        );
        assert!(d.dialog.as_deref().unwrap().starts_with("<dialog id=\"d\""));
        assert_eq!(
            d.expand(&|id| (id == "frame").then(|| "start".into())),
            "\n\t//Movieclip GotoAndPlay Behavior\n\tthis.gotoAndPlay(\"start\");\n\t//End Behavior\n"
        );
    }
}

/// `s` with each run of white space one space, trimmed.
fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An ActionScript string literal's contents (`"start"` → `start`), else `v` as it is.
fn unquote(v: &str) -> String {
    let t = v.trim();
    let q = t.chars().next();
    if t.len() >= 2 && matches!(q, Some('"' | '\'')) && t.ends_with(q.unwrap_or('"')) {
        let mut out = String::new();
        let mut it = t[1..t.len() - 1].chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                if let Some(n) = it.next() {
                    out.push(n);
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    t.to_owned()
}

impl Definition {
    /// A behavior's settings read back from its text (from its marker to its `//End Behavior`
    /// line), as legacy 5.5's dialog shows them when the Action is double-clicked (Go to and Play's
    /// target `this` and frame `start`): the ActionScript matched against it, white space aside,
    /// each `$id$` taking what lies between its neighbours (a literal's quotes taken off). `None`
    /// when it doesn't match.
    pub fn values_of(&self, text: &str) -> Option<Vec<(String, String)>> {
        // The template as literal pieces and property ids.
        enum Piece {
            Lit(String),
            Id(String),
        }
        let mut pieces = Vec::new();
        let mut rest = self.actionscript.as_str();
        while let Some(a) = rest.find('$') {
            let Some(b) = rest[a + 1..].find('$') else {
                break;
            };
            let id = &rest[a + 1..a + 1 + b];
            if self.properties.iter().any(|(p, _)| p == id) {
                pieces.push(Piece::Lit(rest[..a].to_owned()));
                pieces.push(Piece::Id(id.to_owned()));
                rest = &rest[a + 2 + b..];
            } else {
                pieces.push(Piece::Lit(rest[..a + 1].to_owned()));
                rest = &rest[a + 1..];
            }
        }
        pieces.push(Piece::Lit(rest.to_owned()));
        let t = squeeze(text);
        let mut at = 0;
        let mut out: Vec<(String, String)> = Vec::new();
        let mut pending: Option<String> = None;
        for p in &pieces {
            match p {
                Piece::Id(id) => pending = Some(id.clone()),
                Piece::Lit(l) => {
                    let l = squeeze(l);
                    let end = if l.is_empty() {
                        if pending.is_some() { t.len() } else { at }
                    } else if pending.is_none() && at == 0 {
                        t.find(&l)?
                    } else {
                        at + t[at..].find(&l)?
                    };
                    if let Some(id) = pending.take() {
                        let v = t[at..end].trim();
                        let v = if self.literal.iter().any(|x| x == &id) {
                            unquote(v)
                        } else {
                            v.to_owned()
                        };
                        if !out.iter().any(|(k, _)| *k == id) {
                            out.push((id, v));
                        }
                    }
                    at = end + l.len();
                }
            }
        }
        Some(out)
    }
}

/// `script` with behavior `f`'s text replaced by `expanded` (a definition's expanded ActionScript,
/// from its marker to its `//End Behavior` line), in place: its handler and event stay (legacy 5.5
/// rewrites the edited behavior where it is).
pub fn replace(script: &str, f: &Found, expanded: &str) -> String {
    let new = parse(expanded).first().map_or_else(
        || expanded.trim().to_owned(),
        |g| expanded[g.range.0..g.range.1].to_owned(),
    );
    format!("{}{}{}", &script[..f.range.0], new, &script[f.range.1..])
}

#[cfg(test)]
mod edit_tests {
    use super::*;

    /// b3.fla's Go to and Play (legacy 5.5's text), read back and rewritten with frame `intro`, as
    /// legacy 5.5's dialog did.
    #[test]
    fn edit_in_place() {
        let def = parse_definition(include_str!("../behaviors/mc_goto_play.xml")).unwrap();
        let script = "\ron (release) {\r\n\t//Go to and Play Behavior\n\tthis.gotoAndPlay(\"start\");\n\t//End Behavior\n\r}";
        let f = &parse(script)[0];
        let v = def.values_of(&script[f.range.0..f.range.1]).unwrap();
        assert_eq!(
            v,
            [
                ("target".to_owned(), "this".to_owned()),
                ("frame".to_owned(), "start".to_owned())
            ]
        );
        let text = def.expand(&|id| {
            if id == "frame" {
                Some("intro".into())
            } else {
                v.iter().find(|(k, _)| k == id).map(|x| x.1.clone())
            }
        });
        let out = replace(script, f, &text);
        assert_eq!(
            out,
            "\ron (release) {\r\n\t//Go to and Play Behavior\n\tthis.gotoAndPlay(\"intro\");\n\t//End Behavior\n\r}"
        );
    }
}
