//! The Actions panel's Script Assist, as legacy 5.5 has it:
//!
//! - The script is a list of statements, one per line: `if (x) {`, `}`, `} else {`,
//!   `trace("a");`, `// note`. A statement is selected, not typed; its form above the
//!   script edits it, and the script is written again, a tab per block level.
//! - A form's header is "name : tip"; closing braces read "end if", "end function", ….
//!   Fields that take text have an Expression box: unticked, the value is a quoted string.
//! - Forms of their own for goto, if / else if / else, trace, getURL, loadMovie,
//!   setProperty, comment, evaluate, var, set variable, function, return, call function,
//!   on and onClipEvent; any other toolbox entry gets one field per parameter, and
//!   anything else is an `evaluate`.
//! - Adding (the + menu, the toolbox, Esc keys) puts the action after the selected
//!   statement: inside a block when its opening line is selected, after it when its `}` is.
//!   `else` / `else if` go on the selected `if`'s block. Delete removes the selected
//!   statement (a block with what is in it) and selects the one before. ▲ / ▼ move it one
//!   slot, into and out of blocks.

use crate::actions_toolbox::Node;

/// The script's statements, as Script Assist lists them, from code (`\n` line ends).
pub fn split(code: &str) -> Vec<String> {
    let c: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut parens = 0i32;
    // Braces inside an expression (an object literal, a function literal's body).
    let mut inner = 0i32;
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        let t = cur.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() {
            out.push(t);
        }
        cur.clear();
    };
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        // Strings, verbatim.
        if ch == '"' || ch == '\'' {
            cur.push(ch);
            i += 1;
            while i < c.len() {
                cur.push(c[i]);
                if c[i] == '\\' && i + 1 < c.len() {
                    cur.push(c[i + 1]);
                    i += 2;
                    continue;
                }
                i += 1;
                if c[i - 1] == ch {
                    break;
                }
            }
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            let end = c[i..]
                .iter()
                .position(|&x| x == '\n')
                .map_or(c.len(), |p| i + p);
            let text: String = c[i..end].iter().collect();
            if cur.trim().is_empty() {
                out.push(text.trim_end().to_owned());
            } else {
                // A comment after code on its line: its own statement after it.
                flush(&mut cur, &mut out);
                out.push(text.trim_end().to_owned());
            }
            i = end;
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'*') {
            let rest: String = c[i + 2..].iter().collect();
            let end = rest
                .find("*/")
                .map_or(c.len(), |p| i + 2 + rest[..p].chars().count() + 2);
            let text: String = c[i..end.min(c.len())].iter().collect();
            flush(&mut cur, &mut out);
            out.push(text);
            i = end;
            continue;
        }
        match ch {
            '(' => parens += 1,
            ')' => parens -= 1,
            _ => {}
        }
        if parens == 0 && inner == 0 && ch == ';' {
            cur.push(';');
            flush(&mut cur, &mut out);
            i += 1;
            continue;
        }
        if ch == '{' {
            let before = cur.trim_end();
            let expr = parens > 0
                || inner > 0
                || before.is_empty()
                || before.ends_with(['=', '(', ',', ':', '?', '['])
                || before.ends_with("return");
            if expr {
                inner += 1;
                cur.push(ch);
            } else {
                let head = before.split_whitespace().collect::<Vec<_>>().join(" ");
                out.push(format!("{head} {{"));
                cur.clear();
            }
            i += 1;
            continue;
        }
        if ch == '}' {
            if inner > 0 {
                inner -= 1;
                cur.push(ch);
                i += 1;
                continue;
            }
            flush(&mut cur, &mut out);
            i += 1;
            // `} else …{` and do … `} while (…);` stay on the closing line.
            let mut j = i;
            while j < c.len() && c[j].is_whitespace() {
                j += 1;
            }
            let word: String = c[j..].iter().take_while(|x| x.is_alphanumeric()).collect();
            if word == "else" || word == "while" && closes_do(&out) {
                let stop = if word == "else" { '{' } else { ';' };
                let mut k = j;
                let mut p = 0;
                while k < c.len() && !(p == 0 && c[k] == stop) {
                    match c[k] {
                        '(' => p += 1,
                        ')' => p -= 1,
                        _ => {}
                    }
                    k += 1;
                }
                let mid: String = c[j..k.min(c.len())].iter().collect();
                let mid = mid.split_whitespace().collect::<Vec<_>>().join(" ");
                out.push(format!("}} {mid} {stop}").replace(" ;", ";"));
                i = (k + 1).min(c.len());
            } else {
                out.push("}".into());
            }
            continue;
        }
        cur.push(ch);
        i += 1;
    }
    flush(&mut cur, &mut out);
    out
}

/// Whether the block being closed was opened by `do`.
fn closes_do(out: &[String]) -> bool {
    open_of(out, out.len()).is_some_and(|o| out[o] == "do {")
}

/// Whether a statement opens a block / closes one.
pub fn opens(s: &str) -> bool {
    s.ends_with('{') && !s.starts_with("//") && !s.starts_with("/*")
}
pub fn closes(s: &str) -> bool {
    s.starts_with('}')
}

/// The script from its statements: a tab per block level, a line each.
pub fn render(list: &[String]) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for s in list {
        if closes(s) {
            depth = depth.saturating_sub(1);
        }
        if !s.is_empty() {
            out.push_str(&"\t".repeat(depth));
        }
        out.push_str(s);
        out.push('\n');
        if opens(s) {
            depth += 1;
        }
    }
    out
}

/// Each statement's first line in [`render`]'s text (0-based), for the list.
pub fn depths(list: &[String]) -> Vec<usize> {
    let mut d = 0usize;
    list.iter()
        .map(|s| {
            if closes(s) {
                d = d.saturating_sub(1);
            }
            let here = d;
            if opens(s) {
                d += 1;
            }
            here
        })
        .collect()
}

/// The statement that opened the block statement `i` closes (`i` = the list's length: the
/// innermost block still open).
fn open_of(list: &[String], i: usize) -> Option<usize> {
    let mut depth = 0i32;
    for j in (0..i).rev() {
        let s = &list[j];
        if opens(s) {
            if depth == 0 {
                return Some(j);
            }
            depth -= 1;
        }
        if closes(s) {
            depth += 1;
        }
    }
    None
}

/// The statement closing the block statement `i` opens.
fn close_of(list: &[String], i: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (j, s) in list.iter().enumerate().skip(i + 1) {
        if closes(s) {
            if depth == 0 {
                return Some(j);
            }
            depth -= 1;
        }
        if opens(s) {
            depth += 1;
        }
    }
    None
}

/// The statements a selected statement stands for: itself, or a block from its opening
/// line to the end of its `else` chain. `None` for a closing line (not moved or deleted on
/// its own).
pub fn unit(list: &[String], i: usize) -> Option<(usize, usize)> {
    let s = list.get(i)?;
    if closes(s) {
        return None;
    }
    if !opens(s) {
        return Some((i, i));
    }
    let mut end = close_of(list, i)?;
    while list[end].starts_with("} else") {
        end = close_of(list, end)?;
    }
    Some((i, end))
}

/// Where an added statement goes: after the selected one, inside a block whose opening
/// line is selected; at the end without a selection.
pub fn insert_at(list: &[String], sel: Option<usize>) -> usize {
    match sel {
        Some(i) if i < list.len() => i + 1,
        _ => list.len(),
    }
}

/// Adds `stmts` (one statement, or a block's lines); `else` / `else if` (`chain`) go on
/// the block of the `if` the selection is in. Returns the list and the new selection.
pub fn add(list: &[String], sel: Option<usize>, stmts: &[String]) -> (Vec<String>, Option<usize>) {
    let mut l = list.to_vec();
    if let Some(first) = stmts.first()
        && first.starts_with("} else")
    {
        // The `if` (or `else if`) the selection is on or in.
        let mut at = sel.filter(|&i| i < l.len());
        while let Some(i) = at {
            if l[i].starts_with("if ") || l[i].starts_with("} else if") {
                break;
            }
            at = open_of(&l, i);
        }
        let Some(i) = at else {
            return (l, sel);
        };
        let Some(c) = close_of(&l, i) else {
            return (l, sel);
        };
        if l[c] == "}" {
            l[c] = first.clone();
            l.insert(c + 1, "}".into());
        } else if !first.starts_with("} else {") {
            // An `else if` before an existing else (which closes it).
            l.insert(c, first.clone());
        } else {
            return (l, sel);
        }
        return (l, Some(c));
    }
    let at = insert_at(&l, sel);
    for (k, s) in stmts.iter().enumerate() {
        l.insert(at + k, s.clone());
    }
    (l, Some(at))
}

/// Delete: the selected statement (a block with its contents) goes; the one before is
/// selected.
pub fn delete(list: &[String], sel: usize) -> Option<(Vec<String>, Option<usize>)> {
    let (a, b) = unit(list, sel)?;
    let mut l = list.to_vec();
    l.drain(a..=b);
    let s = if l.is_empty() {
        None
    } else {
        Some(a.saturating_sub(1))
    };
    Some((l, s))
}

/// ▲ (`up`) / ▼: the selected statement (or block) one slot up or down, into and out of blocks as
/// legacy 5.5 moves it.
pub fn move_by(list: &[String], sel: usize, up: bool) -> Option<(Vec<String>, usize)> {
    let (a, b) = unit(list, sel)?;
    let mut l = list.to_vec();
    if up {
        if a == 0 {
            return None;
        }
        let part: Vec<String> = l.drain(a..=b).collect();
        for (k, s) in part.into_iter().enumerate() {
            l.insert(a - 1 + k, s);
        }
        Some((l, a - 1))
    } else {
        if b + 1 >= l.len() {
            return None;
        }
        let n = b - a + 1;
        let part: Vec<String> = l.drain(a..=b).collect();
        // After the next statement (its slot in the shorter list).
        let at = a + 1;
        for (k, s) in part.into_iter().enumerate() {
            l.insert(at + k, s);
        }
        let _ = n;
        Some((l, at))
    }
}

// ---------------------------------------------------------------------------------------
// Forms.

/// A form's field.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// Text, with an Expression box (`Some`) and suggestions (a combo).
    Text {
        label: &'static str,
        value: String,
        expr: Option<bool>,
        options: Vec<String>,
        multiline: bool,
    },
    /// A list to pick from.
    Choice {
        label: &'static str,
        options: Vec<String>,
        sel: usize,
    },
    /// Radio buttons.
    Radio {
        label: &'static str,
        options: Vec<String>,
        sel: usize,
    },
    /// Checkboxes.
    Checks {
        label: &'static str,
        options: Vec<(String, bool)>,
    },
    Check {
        label: &'static str,
        on: bool,
    },
}

/// The kinds of statement with their own form.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Goto,
    If,
    ElseIf,
    Else,
    /// A closing `}`: "end if", "end function", ….
    End(String),
    Trace,
    GetUrl,
    LoadMovie,
    SetProperty,
    Comment,
    Evaluate,
    Var,
    SetVariable,
    Function,
    Return,
    CallFunction,
    On,
    OnClipEvent,
    /// A toolbox entry by its parameters: its name, the parameters' names.
    Generic(String, Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub kind: Kind,
    pub header: String,
    pub fields: Vec<Field>,
}

const PROPERTIES: [(&str, &str); 14] = [
    ("_alpha", ""),
    ("_focusrect", " (Show focus rectangle)"),
    ("_height", ""),
    ("_highquality", " (High quality)"),
    ("_name", ""),
    ("_quality", " (Quality)"),
    ("_rotation", ""),
    ("_soundbuftime", " (Sound buffer time)"),
    ("_visible", ""),
    ("_width", ""),
    ("_x", ""),
    ("_xscale", ""),
    ("_y", ""),
    ("_yscale", ""),
];
const SEND: [&str; 3] = ["Don't send", "Send using GET", "Send using POST"];
const WINDOWS: [&str; 4] = ["_self", "_blank", "_parent", "_top"];
const GOTO_TYPES: [&str; 5] = [
    "Frame Number",
    "Frame Label",
    "Expression",
    "Next Frame",
    "Previous Frame",
];
const CURRENT_SCENE: &str = "\u{2039}current scene\u{203A}";
const NEXT_SCENE: &str = "\u{2039}next scene\u{203A}";
const PREV_SCENE: &str = "\u{2039}previous scene\u{203A}";
const BUTTON_EVENTS: [(&str, &str); 8] = [
    ("Press", "press"),
    ("Release", "release"),
    ("Release Outside", "releaseOutside"),
    ("Key Press:", "keyPress"),
    ("Roll Over", "rollOver"),
    ("Roll Out", "rollOut"),
    ("Drag Over", "dragOver"),
    ("Drag Out", "dragOut"),
];
const CLIP_EVENTS: [(&str, &str); 9] = [
    ("Load", "load"),
    ("EnterFrame", "enterFrame"),
    ("Unload", "unload"),
    ("Mouse down", "mouseDown"),
    ("Mouse up", "mouseUp"),
    ("Mouse move", "mouseMove"),
    ("Key down", "keyDown"),
    ("Key up", "keyUp"),
    ("Data", "data"),
];

/// Top-level comma-separated arguments.
fn args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut esc = false;
    for ch in s.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(cur.trim().to_owned());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

/// A string literal's text (`None`: not one string literal).
fn unquote(s: &str) -> Option<String> {
    let s = s.trim();
    let q = s.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    if s.len() < 2 || !s.ends_with(q) {
        return None;
    }
    let body = &s[1..s.len() - 1];
    let mut out = String::new();
    let mut esc = false;
    for ch in body.chars() {
        if esc {
            out.push(match ch {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                c => c,
            });
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == q {
            return None;
        } else {
            out.push(ch);
        }
    }
    Some(out)
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A text field holding an argument: a string literal unticked and unquoted.
fn arg_field(label: &'static str, a: Option<&str>, options: &[&str]) -> Field {
    let (value, expr) = match a {
        None => (String::new(), false),
        Some(a) => match unquote(a) {
            Some(v) => (v, false),
            None => (a.to_owned(), true),
        },
    };
    Field::Text {
        label,
        value,
        expr: Some(expr),
        options: options.iter().map(|s| (*s).to_owned()).collect(),
        multiline: false,
    }
}

fn text_field(label: &'static str, v: &str) -> Field {
    Field::Text {
        label,
        value: v.to_owned(),
        expr: None,
        options: Vec::new(),
        multiline: false,
    }
}

/// A field's value as code: quoted unless it's an expression.
fn code(f: &Field) -> String {
    match f {
        Field::Text {
            value,
            expr: Some(false),
            ..
        } => quote(value),
        Field::Text { value, .. } => value.trim().to_owned(),
        _ => String::new(),
    }
}

fn value(f: &Field) -> &str {
    match f {
        Field::Text { value, .. } => value.trim(),
        _ => "",
    }
}

fn picked(f: &Field) -> usize {
    match f {
        Field::Choice { sel, .. } | Field::Radio { sel, .. } => *sel,
        _ => 0,
    }
}

/// `name(args)` and the rest of a call statement, if `s` is one.
fn call(s: &str) -> Option<(&str, Vec<String>)> {
    let s = s.trim().strip_suffix(';').unwrap_or(s.trim());
    let open = s.find('(')?;
    let name = s[..open].trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '$')
        || !s.ends_with(')')
    {
        return None;
    }
    // The parentheses must close at the end.
    let inner = &s[open + 1..s.len() - 1];
    let mut depth = 0i32;
    for ch in inner.chars() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some((name, args(inner)))
}

/// The text between `head (` and `) {`.
fn condition<'a>(s: &'a str, head: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(head)?.trim_start().strip_prefix('(')?;
    let rest = rest.strip_suffix('{')?.trim_end().strip_suffix(')')?;
    Some(rest.trim())
}

/// The form of statement `i` (`list` for what a `}` closes), with toolbox entries `tb`
/// for headers and other actions' parameters, the document's scene names and frame labels.
pub fn form(list: &[String], i: usize, tb: &[Node], scenes: &[String], labels: &[String]) -> Form {
    let s = list[i].trim();
    let head = |id: &str, fallback: &str, tip: &str| -> String {
        match find(tb, id) {
            Some(n) if !n.tip.is_empty() => format!("{} : {}", n.name, n.tip),
            _ => format!("{fallback} : {tip}"),
        }
    };
    let mk = |kind: Kind, header: String, fields: Vec<Field>| Form {
        kind,
        header,
        fields,
    };
    // Closing lines.
    if s == "}" {
        let opener = open_of(list, i)
            .map(|o| list[o].clone())
            .unwrap_or_default();
        let word = opener
            .trim_start_matches("} ")
            .split(|c: char| !c.is_alphanumeric())
            .next()
            .unwrap_or("")
            .to_owned();
        let word = if word == "else" {
            "if".to_owned()
        } else {
            word
        };
        return mk(Kind::End(word.clone()), format!("end {word}"), Vec::new());
    }
    if let Some(c) = condition(s, "} else if") {
        return mk(
            Kind::ElseIf,
            head(
                "else if",
                "else if",
                "Inside if, perform actions if alternate condition is true",
            ),
            vec![text_field("Condition:", c)],
        );
    }
    if s == "} else {" {
        return mk(
            Kind::Else,
            head(
                "else",
                "else",
                "Inside if, perform actions if condition is false",
            ),
            Vec::new(),
        );
    }
    if let Some(c) = condition(s, "if") {
        return mk(
            Kind::If,
            head("if", "if", "Performs actions if a condition is true"),
            vec![text_field("Condition:", c)],
        );
    }
    if let Some(c) = condition(s, "onClipEvent") {
        let sel = CLIP_EVENTS.iter().position(|(_, e)| *e == c).unwrap_or(0);
        return mk(
            Kind::OnClipEvent,
            head(
                "onClipEvent",
                "onClipEvent",
                "Performs actions when a particular movie clip event occurs",
            ),
            vec![Field::Radio {
                label: "Event:",
                options: CLIP_EVENTS.iter().map(|(l, _)| (*l).to_owned()).collect(),
                sel,
            }],
        );
    }
    if let Some(c) = condition(s, "on") {
        let parts = args(c);
        let mut key = String::new();
        let options = BUTTON_EVENTS
            .iter()
            .map(|(l, e)| {
                let on = parts.iter().any(|p| {
                    if *e == "keyPress" {
                        let k = p.strip_prefix("keyPress");
                        if let Some(k) = k {
                            key = unquote(k.trim()).unwrap_or_default();
                            return true;
                        }
                        false
                    } else {
                        p == e
                    }
                });
                ((*l).to_owned(), on)
            })
            .collect();
        return mk(
            Kind::On,
            head(
                "on",
                "on",
                "Performs actions when a particular mouse event occurs",
            ),
            vec![
                Field::Checks {
                    label: "Event:",
                    options,
                },
                text_field("Key:", &key),
            ],
        );
    }
    if s.starts_with("function ") && opens(s) {
        let sig = s
            .trim_start_matches("function ")
            .trim_end_matches('{')
            .trim();
        let (name, rest) = sig.split_once('(').unwrap_or((sig, ")"));
        let (params, ty) = rest.rsplit_once(')').unwrap_or((rest, ""));
        let ty = ty.trim().trim_start_matches(':').trim();
        return mk(
            Kind::Function,
            head("function", "function", "Declares a user-defined function"),
            vec![
                text_field("Name:", name.trim()),
                text_field("Parameters:", params.trim()),
                text_field("Type:", ty),
                Field::Check {
                    label: "Add Import Action for Type",
                    on: true,
                },
            ],
        );
    }
    if s.starts_with("//") || s.starts_with("/*") {
        let multi = s.starts_with("/*");
        let body = if multi {
            s.trim_start_matches("/*").trim_end_matches("*/").trim()
        } else {
            s.trim_start_matches("//").trim()
        };
        return mk(
            Kind::Comment,
            head(
                "comment",
                "//, /* */",
                "Insert a comment to help document your script",
            )
            .replacen("comment :", "//, /* */ :", 1),
            vec![
                Field::Text {
                    label: "Comment:",
                    value: body.to_owned(),
                    expr: None,
                    options: Vec::new(),
                    multiline: multi,
                },
                Field::Check {
                    label: "Multiline",
                    on: multi,
                },
            ],
        );
    }
    let body = s.strip_suffix(';').unwrap_or(s).trim();
    if body == "return" || body.starts_with("return ") {
        return mk(
            Kind::Return,
            head("return", "return", "Returns a value from a function"),
            vec![text_field(
                "Value:",
                body.trim_start_matches("return").trim(),
            )],
        );
    }
    if let Some(v) = body.strip_prefix("var ") {
        let (v, ty) = match v.split_once(':') {
            Some((name, rest)) if !name.contains('=') => {
                let (t, init) = rest
                    .split_once('=')
                    .map_or((rest, None), |(t, i)| (t, Some(i)));
                let joined = match init {
                    Some(i) => format!("{} = {}", name.trim(), i.trim()),
                    None => name.trim().to_owned(),
                };
                (joined, t.trim().to_owned())
            }
            _ => (v.trim().to_owned(), String::new()),
        };
        return mk(
            Kind::Var,
            head("var", "var", "Declares local variables"),
            vec![
                Field::Text {
                    label: "Variables:",
                    value: v,
                    expr: None,
                    options: Vec::new(),
                    multiline: true,
                },
                text_field("Type:", &ty),
                Field::Check {
                    label: "Add Import Action for Type",
                    on: true,
                },
            ],
        );
    }
    if let Some((name, a)) = call(body) {
        match name {
            "gotoAndPlay" | "gotoAndStop" | "nextFrame" | "prevFrame" | "nextScene"
            | "prevScene" => {
                let mut scene_opts = vec![
                    CURRENT_SCENE.to_owned(),
                    NEXT_SCENE.to_owned(),
                    PREV_SCENE.to_owned(),
                ];
                scene_opts.extend(scenes.iter().cloned());
                let (play, scene, ty, frame) = match name {
                    "nextFrame" => (0, CURRENT_SCENE.to_owned(), 3, String::new()),
                    "prevFrame" => (0, CURRENT_SCENE.to_owned(), 4, String::new()),
                    "nextScene" => (1, NEXT_SCENE.to_owned(), 0, "1".to_owned()),
                    "prevScene" => (1, PREV_SCENE.to_owned(), 0, "1".to_owned()),
                    _ => {
                        let play = usize::from(name == "gotoAndStop");
                        let (scene, f) = match a.as_slice() {
                            [s, f] => (unquote(s).unwrap_or_else(|| s.clone()), f.clone()),
                            [f] => (CURRENT_SCENE.to_owned(), f.clone()),
                            _ => (CURRENT_SCENE.to_owned(), "1".to_owned()),
                        };
                        let (ty, frame) = match unquote(&f) {
                            Some(l) => (1, l),
                            None if f.parse::<f64>().is_ok() => (0, f),
                            None => (2, f),
                        };
                        (play, scene, ty, frame)
                    }
                };
                return mk(
                    Kind::Goto,
                    head("goto", "goto", "Go to the specified frame of the movie"),
                    vec![
                        Field::Radio {
                            label: "",
                            options: vec!["Go to and play".into(), "Go to and stop".into()],
                            sel: play,
                        },
                        Field::Text {
                            label: "Scene:",
                            value: scene,
                            expr: None,
                            options: scene_opts,
                            multiline: false,
                        },
                        Field::Choice {
                            label: "Type:",
                            options: GOTO_TYPES.iter().map(|s| (*s).to_owned()).collect(),
                            sel: ty,
                        },
                        Field::Text {
                            label: "Frame:",
                            value: frame,
                            expr: None,
                            options: labels.to_vec(),
                            multiline: false,
                        },
                    ],
                );
            }
            "trace" => {
                return mk(
                    Kind::Trace,
                    head("trace", "trace", "Sends a message to the Output window"),
                    vec![arg_field("Message:", a.first().map(String::as_str), &[])],
                );
            }
            "getURL" => {
                return mk(
                    Kind::GetUrl,
                    head(
                        "getURL",
                        "getURL",
                        "Tell Web browser to navigate to specified URL",
                    ),
                    vec![
                        arg_field("URL:", a.first().map(String::as_str), &[]),
                        arg_field("Window:", a.get(1).map(String::as_str), &WINDOWS),
                        send_field(a.get(2)),
                    ],
                );
            }
            "loadMovie" | "loadMovieNum" => {
                let level = name == "loadMovieNum";
                let mut loc = arg_field("Location:", a.get(1).map(String::as_str), &[]);
                if level && let Field::Text { expr, .. } = &mut loc {
                    *expr = Some(true);
                }
                return mk(
                    Kind::LoadMovie,
                    head(
                        "loadMovie",
                        "loadMovie",
                        "Loads a SWF, JPEG, GIF or PNG from an URL into a movie clip",
                    ),
                    vec![
                        arg_field("URL:", a.first().map(String::as_str), &[]),
                        Field::Choice {
                            label: "Location:",
                            options: vec!["Target".into(), "Level".into()],
                            sel: usize::from(level),
                        },
                        loc,
                        send_field(a.get(2)),
                    ],
                );
            }
            "setProperty" => {
                let p = a.get(1).map(|s| s.trim().to_owned()).unwrap_or_default();
                let sel = PROPERTIES.iter().position(|(n, _)| *n == p).unwrap_or(0);
                return mk(
                    Kind::SetProperty,
                    head(
                        "setProperty",
                        "setProperty",
                        "Set a property of a movie clip",
                    ),
                    vec![
                        Field::Choice {
                            label: "Property:",
                            options: PROPERTIES.iter().map(|(n, d)| format!("{n}{d}")).collect(),
                            sel,
                        },
                        arg_field("Target:", a.first().map(String::as_str), &[]),
                        arg_field("Value:", a.get(2).map(String::as_str), &[]),
                    ],
                );
            }
            _ => {}
        }
        // Another toolbox action, by its parameters.
        if !name.contains('.')
            && let Some(n) = find_named(tb, name)
            && let Some(t) = &n.text
            && t.trim_start().starts_with(&format!("{name}("))
        {
            let params = template_params(t);
            let header = if n.tip.is_empty() {
                n.name.clone()
            } else {
                format!("{} : {}", n.name, n.tip)
            };
            let fields = params
                .iter()
                .enumerate()
                .map(|(k, p)| Field::Text {
                    label: leak_label(p),
                    value: a.get(k).cloned().unwrap_or_default(),
                    expr: None,
                    options: Vec::new(),
                    multiline: false,
                })
                .collect();
            return mk(Kind::Generic(name.to_owned(), params), header, fields);
        }
        // A function or method call.
        let (object, method) = match name.rsplit_once('.') {
            Some((o, m)) => (o.to_owned(), m.to_owned()),
            None => (String::new(), name.to_owned()),
        };
        return mk(
            Kind::CallFunction,
            "call function".into(),
            vec![
                text_field("Object:", &object),
                text_field("Method:", &method),
                text_field("Parameters:", &a.join(",")),
            ],
        );
    }
    // `name = value`: set variable.
    if let Some((lhs, rhs)) = assignment(body) {
        return mk(
            Kind::SetVariable,
            head("set variable", "set variable", "Set a variable"),
            vec![
                Field::Text {
                    label: "Variable:",
                    value: lhs.to_owned(),
                    expr: Some(false),
                    options: Vec::new(),
                    multiline: false,
                },
                arg_field("Value:", Some(rhs), &[]),
            ],
        );
    }
    if let Some((name, a)) = call(body).filter(|(n, _)| *n == "set") {
        let _ = name;
        return mk(
            Kind::SetVariable,
            head("set variable", "set variable", "Set a variable"),
            vec![
                Field::Text {
                    label: "Variable:",
                    value: a.first().cloned().unwrap_or_default(),
                    expr: Some(true),
                    options: Vec::new(),
                    multiline: false,
                },
                arg_field("Value:", a.get(1).map(String::as_str), &[]),
            ],
        );
    }
    // Other blocks (while, for, with, …): their header, by the toolbox entry.
    if opens(s) {
        let word: String = s.chars().take_while(|c| c.is_alphanumeric()).collect();
        let header = match find_named(tb, &word) {
            Some(n) if !n.tip.is_empty() => format!("{} : {}", n.name, n.tip),
            _ => word.clone(),
        };
        let inside = s
            .trim_start_matches(word.as_str())
            .trim()
            .trim_end_matches('{')
            .trim();
        let inside = inside
            .strip_prefix('(')
            .and_then(|x| x.strip_suffix(')'))
            .unwrap_or(inside);
        let fields = if inside.is_empty() {
            Vec::new()
        } else {
            vec![text_field("Condition:", inside)]
        };
        return mk(Kind::Generic(word, Vec::new()), header, fields);
    }
    mk(
        Kind::Evaluate,
        head("evaluate", "evaluate", "Evaluates an arbitrary expression"),
        vec![text_field("Expression:", body)],
    )
}

fn send_field(a: Option<&String>) -> Field {
    let sel = match a
        .and_then(|s| unquote(s))
        .as_deref()
        .map(str::to_ascii_uppercase)
        .as_deref()
    {
        Some("GET") => 1,
        Some("POST") => 2,
        _ => 0,
    };
    Field::Choice {
        label: "Variables:",
        options: SEND.iter().map(|s| (*s).to_owned()).collect(),
        sel,
    }
}

/// `lhs = rhs` with a plain name on the left.
fn assignment(s: &str) -> Option<(&str, &str)> {
    let i = s.find('=')?;
    let (l, r) = (s[..i].trim(), s[i + 1..].trim());
    if r.starts_with('=')
        || l.is_empty()
        || !l
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '$')
        || l.ends_with(['!', '<', '>', '+', '-', '*', '/'])
    {
        return None;
    }
    Some((l, r))
}

/// A parameter's field label ("target" → "Target:"), kept for the program's life (the
/// toolbox's names are few and fixed).
fn leak_label(p: &str) -> &'static str {
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut c = p.chars();
    let label = match c.next() {
        Some(f) => format!("{}{}:", f.to_uppercase(), c.as_str()),
        None => ":".into(),
    };
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = seen.iter().find(|l| **l == label) {
        return l;
    }
    let l: &'static str = Box::leak(label.into_boxed_str());
    seen.push(l);
    l
}

/// A toolbox template's parameter names (`gotoAndPlay(% frame %)` → `frame`).
fn template_params(t: &str) -> Vec<String> {
    let Some(a) = t.find('%') else {
        return Vec::new();
    };
    let Some(b) = t[a + 1..].find('%') else {
        return Vec::new();
    };
    t[a + 1..a + 1 + b]
        .split(',')
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect()
}

/// The statement a form writes.
pub fn emit(f: &Form) -> String {
    let fl = &f.fields;
    match &f.kind {
        Kind::If => format!("if ({}) {{", value(&fl[0])),
        Kind::ElseIf => format!("}} else if ({}) {{", value(&fl[0])),
        Kind::Else => "} else {".into(),
        Kind::End(_) => "}".into(),
        Kind::Trace => format!("trace({});", code(&fl[0])),
        Kind::GetUrl => {
            let mut a = vec![code(&fl[0])];
            let send = picked(&fl[2]);
            if !value(&fl[1]).is_empty() || send > 0 {
                a.push(code(&fl[1]));
            }
            if send > 0 {
                a.push(quote(if send == 1 { "GET" } else { "POST" }));
            }
            format!("getURL({});", a.join(", "))
        }
        Kind::LoadMovie => {
            let level = picked(&fl[1]) == 1;
            let loc = if level {
                value(&fl[2]).to_owned()
            } else {
                code(&fl[2])
            };
            let mut a = vec![code(&fl[0]), loc];
            let send = picked(&fl[3]);
            if send > 0 {
                a.push(quote(if send == 1 { "GET" } else { "POST" }));
            }
            let name = if level { "loadMovieNum" } else { "loadMovie" };
            format!("{name}({});", a.join(", "))
        }
        Kind::SetProperty => format!(
            "setProperty({}, {}, {});",
            code(&fl[1]),
            PROPERTIES[picked(&fl[0]).min(PROPERTIES.len() - 1)].0,
            code(&fl[2])
        ),
        Kind::Comment => {
            let multi = matches!(fl[1], Field::Check { on: true, .. });
            let v = value(&fl[0]);
            if multi {
                format!("/* {v} */")
            } else if v.is_empty() {
                "//".into()
            } else {
                format!("// {v}")
            }
        }
        Kind::Evaluate => {
            let v = value(&fl[0]);
            if v.is_empty() {
                String::new()
            } else {
                format!("{v};")
            }
        }
        Kind::Var => {
            let v = value(&fl[0]);
            let ty = value(&fl[1]);
            let v = if ty.is_empty() {
                v.to_owned()
            } else {
                match v.split_once('=') {
                    Some((n, i)) => format!("{}:{ty} = {}", n.trim(), i.trim()),
                    None => format!("{v}:{ty}"),
                }
            };
            format!("var {v};")
        }
        Kind::SetVariable => {
            if matches!(
                fl[0],
                Field::Text {
                    expr: Some(true),
                    ..
                }
            ) {
                format!("set({}, {});", value(&fl[0]), code(&fl[1]))
            } else {
                format!("{} = {};", value(&fl[0]), code(&fl[1]))
            }
        }
        Kind::Function => {
            let ty = value(&fl[2]);
            let ty = if ty.is_empty() {
                String::new()
            } else {
                format!(":{ty}")
            };
            format!("function {}({}){ty} {{", value(&fl[0]), value(&fl[1]))
        }
        Kind::Return => {
            let v = value(&fl[0]);
            if v.is_empty() {
                "return;".into()
            } else {
                format!("return {v};")
            }
        }
        Kind::CallFunction => {
            let o = value(&fl[0]);
            let m = value(&fl[1]);
            let name = if o.is_empty() {
                m.to_owned()
            } else {
                format!("{o}.{m}")
            };
            format!("{name}({});", value(&fl[2]))
        }
        Kind::On => {
            let Field::Checks { options, .. } = &fl[0] else {
                return String::new();
            };
            let ev: Vec<String> = options
                .iter()
                .zip(BUTTON_EVENTS)
                .filter(|((_, on), _)| *on)
                .map(|(_, (_, e))| {
                    if e == "keyPress" {
                        format!("keyPress {}", quote(value(&fl[1])))
                    } else {
                        e.to_owned()
                    }
                })
                .collect();
            format!("on ({}) {{", ev.join(", "))
        }
        Kind::OnClipEvent => format!(
            "onClipEvent ({}) {{",
            CLIP_EVENTS[picked(&fl[0]).min(CLIP_EVENTS.len() - 1)].1
        ),
        Kind::Goto => {
            let play = picked(&fl[0]) == 0;
            let scene = value(&fl[1]);
            let ty = picked(&fl[2]);
            match (scene, ty) {
                (s, _) if s == NEXT_SCENE => return "nextScene();".into(),
                (s, _) if s == PREV_SCENE => return "prevScene();".into(),
                (_, 3) => return "nextFrame();".into(),
                (_, 4) => return "prevFrame();".into(),
                _ => {}
            }
            let frame = match ty {
                1 => quote(value(&fl[3])),
                _ => {
                    let v = value(&fl[3]);
                    if v.is_empty() {
                        "1".into()
                    } else {
                        v.to_owned()
                    }
                }
            };
            let name = if play { "gotoAndPlay" } else { "gotoAndStop" };
            if scene.is_empty() || scene == CURRENT_SCENE {
                format!("{name}({frame});")
            } else {
                format!("{name}({}, {frame});", quote(scene))
            }
        }
        Kind::Generic(name, params) => {
            if params.is_empty() && fl.len() == 1 {
                // A block header with its condition (while, for, with, …).
                return format!("{name} ({}) {{", value(&fl[0]));
            }
            if params.is_empty() && fl.is_empty() && f.header.is_empty() {
                return format!("{name}();");
            }
            let mut a: Vec<String> = fl.iter().map(|x| value(x).to_owned()).collect();
            while a.last().is_some_and(String::is_empty) {
                a.pop();
            }
            format!("{name}({});", a.join(", "))
        }
    }
}

/// A toolbox entry by its `id` (legacy 5.5's), else its name.
pub fn find<'a>(tb: &'a [Node], id: &str) -> Option<&'a Node> {
    for n in tb {
        if n.text.is_some() && n.id.as_deref() == Some(id) {
            return Some(n);
        }
        if let Some(f) = find(&n.children, id) {
            return Some(f);
        }
    }
    find_named(tb, id)
}

/// An action entry by name.
fn find_named<'a>(tb: &'a [Node], name: &str) -> Option<&'a Node> {
    for n in tb {
        if n.text.is_some() && n.name == name {
            return Some(n);
        }
        if let Some(f) = find_named(&n.children, name) {
            return Some(f);
        }
    }
    None
}

/// What adding toolbox entry `n` puts in the script, as legacy 5.5 adds it: its own defaults for
/// the actions with a form of their own, else the entry's text without its parameter hints.
pub fn added(n: &Node) -> Vec<String> {
    let lines = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let key = n.id.as_deref().unwrap_or(n.name.as_str());
    match key {
        "goto" => lines(&["gotoAndPlay(1);"]),
        "getURL" => lines(&["getURL(\"\");"]),
        "loadMovie" => lines(&["loadMovieNum(\"\", 0);"]),
        "setProperty" => lines(&["setProperty(\"\", _alpha, \"\");"]),
        "trace" => lines(&["trace(\"\");"]),
        "comment" => lines(&["//"]),
        "evaluate" => lines(&[""]),
        "if" => lines(&["if (not_set_yet) {", "}"]),
        "else" => lines(&["} else {"]),
        "else if" => lines(&["} else if (not_set_yet) {"]),
        "var" => lines(&["var not_set_yet;"]),
        "function" => lines(&["function not_set_yet() {", "}"]),
        "return" => lines(&["return;"]),
        "generic call function" | "call function" => lines(&["not_set_yet();"]),
        "set variable" => lines(&["not_set_yet = \"\";"]),
        "on" => lines(&["on (release) {", "}"]),
        "onClipEvent" => lines(&["onClipEvent (load) {", "}"]),
        _ => {
            let (text, _) = crate::actions_toolbox::insertion(n.text.as_deref().unwrap_or(""));
            let v = split(&text);
            if v.is_empty() {
                vec![text.trim().to_owned()]
            } else {
                v
            }
        }
    }
}

/// Draws a form; returns whether a value was changed (to write the statement again).
pub fn form_ui(ui: &mut egui::Ui, f: &mut Form) -> bool {
    let mut changed = false;
    ui.label(egui::RichText::new(&f.header).small());
    ui.add_space(4.0);
    if f.fields.is_empty() {
        ui.label("No Parameters.");
        return false;
    }
    let goto_ty = if f.kind == Kind::Goto {
        picked(&f.fields[2])
    } else {
        0
    };
    let level = f.kind == Kind::LoadMovie && picked(&f.fields[1]) == 1;
    egui::Grid::new("script assist form")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for (k, field) in f.fields.iter_mut().enumerate() {
                // goto's Frame isn't used for Next / Previous Frame; loadMovie's Location
                // combo shares the row with its field.
                let on = !(f.kind == Kind::Goto && k == 3 && goto_ty >= 3);
                if f.kind == Kind::LoadMovie && k == 2 {
                    continue;
                }
                match field {
                    Field::Text {
                        label,
                        value,
                        expr,
                        options,
                        multiline,
                    } => {
                        ui.label(*label);
                        ui.horizontal(|ui| {
                            let w = (ui.available_width()
                                - if expr.is_some() { 100.0 } else { 0.0 })
                            .max(120.0);
                            let edit = if *multiline {
                                egui::TextEdit::multiline(value).desired_rows(2)
                            } else {
                                egui::TextEdit::singleline(value)
                            };
                            let r = ui.add_enabled(on, edit.desired_width(w - 24.0));
                            changed |= r.lost_focus() || (*multiline && r.changed());
                            if !options.is_empty() {
                                egui::ComboBox::from_id_salt(("sa combo", k))
                                    .selected_text("")
                                    .width(16.0)
                                    .show_ui(ui, |ui| {
                                        for o in options.iter() {
                                            if ui.selectable_label(value == o, o).clicked() {
                                                *value = o.clone();
                                                changed = true;
                                            }
                                        }
                                    });
                            }
                            if let Some(e) = expr {
                                changed |= ui.checkbox(e, "Expression").changed();
                            }
                        });
                        ui.end_row();
                    }
                    Field::Choice {
                        label,
                        options,
                        sel,
                    } => {
                        ui.label(*label);
                        egui::ComboBox::from_id_salt(("sa choice", k))
                            .selected_text(options.get(*sel).cloned().unwrap_or_default())
                            .width(260.0)
                            .show_ui(ui, |ui| {
                                for (i, o) in options.iter().enumerate() {
                                    changed |= ui.selectable_value(sel, i, o).changed();
                                }
                            });
                        ui.end_row();
                    }
                    Field::Radio {
                        label,
                        options,
                        sel,
                    } => {
                        ui.label(*label);
                        if options.len() > 3 {
                            egui::Grid::new(("sa radios", k))
                                .num_columns(3)
                                .show(ui, |ui| {
                                    for (i, o) in options.iter().enumerate() {
                                        changed |= ui.radio_value(sel, i, o).changed();
                                        if i % 3 == 2 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        } else {
                            ui.horizontal(|ui| {
                                for (i, o) in options.iter().enumerate() {
                                    changed |= ui.radio_value(sel, i, o).changed();
                                }
                            });
                        }
                        ui.end_row();
                    }
                    Field::Checks { label, options } => {
                        ui.label(*label);
                        egui::Grid::new(("sa checks", k))
                            .num_columns(2)
                            .show(ui, |ui| {
                                for (i, (o, on)) in options.iter_mut().enumerate() {
                                    changed |= ui.checkbox(on, o.as_str()).changed();
                                    if i % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });
                        ui.end_row();
                    }
                    Field::Check { label, on } => {
                        ui.label("");
                        changed |= ui.checkbox(on, *label).changed();
                        ui.end_row();
                    }
                }
            }
        });
    // loadMovie's target / level field.
    if f.kind == Kind::LoadMovie
        && let Field::Text { value, expr, .. } = &mut f.fields[2]
    {
        ui.horizontal(|ui| {
            ui.label(if level { "Level:" } else { "Target:" });
            let r = ui.add(egui::TextEdit::singleline(value).desired_width(260.0));
            changed |= r.lost_focus();
            if !level && let Some(e) = expr {
                changed |= ui.checkbox(e, "Expression").changed();
            }
        });
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    const S2: &str = "gotoAndStop(\"intro\");\nif (x > 1) {\n\ttrace(\"big\");\n} else if (x < 0) {\n\ttrace(x);\n} else {\n\tstop();\n}\ngetURL(\"http://a.com\", \"_blank\", \"GET\");\nloadMovie(\"a.swf\", _root.holder, \"POST\");\nsetProperty(\"_root.mc\", _alpha, 50);\n// a comment\nx++;\nvar y = 5;\nz = \"hello\";\nfunction f(a, b) {\n\treturn a + b;\n}\nf(1, 2);\nMath.abs(-3);\n";

    fn kinds(list: &[String]) -> Vec<Kind> {
        (0..list.len())
            .map(|i| form(list, i, &[], &[], &[]).kind)
            .collect()
    }

    /// The probe's script (s2.jsfl): one statement a line, each with legacy 5.5's form.
    #[test]
    fn probe_script_statements_and_forms() {
        let l = split(S2);
        assert_eq!(l.len(), 20);
        assert_eq!(render(&l), S2);
        use Kind::*;
        assert_eq!(
            kinds(&l),
            vec![
                Goto,
                If,
                Trace,
                ElseIf,
                Trace,
                Else,
                // Without legacy 5.5's toolbox `stop()` is a call.
                CallFunction,
                End("if".into()),
                GetUrl,
                LoadMovie,
                SetProperty,
                Comment,
                Evaluate,
                Var,
                SetVariable,
                Function,
                Return,
                End("function".into()),
                CallFunction,
                CallFunction,
            ]
        );
        // Each form writes its statement back as it was.
        for i in 0..l.len() {
            let f = form(&l, i, &[], &[], &[]);
            // Parameters as the form holds them (legacy 5.5's status line: `f(1,2);`).
            let want = if i == 18 { "f(1,2);" } else { l[i].as_str() };
            assert_eq!(emit(&f), want, "statement {i}");
        }
    }

    /// The forms' fields as legacy 5.5 showed them.
    #[test]
    fn form_fields() {
        let l = split(S2);
        let f = form(&l, 0, &[], &[], &[]);
        assert!(matches!(&f.fields[0], Field::Radio { sel: 1, .. }));
        assert!(matches!(&f.fields[2], Field::Choice { sel: 1, .. }));
        assert_eq!(value(&f.fields[3]), "intro");
        let f = form(&l, 2, &[], &[], &[]);
        assert!(
            matches!(&f.fields[0], Field::Text { expr: Some(false), value, .. } if value == "big")
        );
        let f = form(&l, 4, &[], &[], &[]);
        assert!(matches!(
            &f.fields[0],
            Field::Text {
                expr: Some(true),
                ..
            }
        ));
        let f = form(&l, 10, &[], &[], &[]);
        assert!(
            matches!(&f.fields[1], Field::Text { expr: Some(false), value, .. } if value == "_root.mc")
        );
        assert!(matches!(
            &f.fields[2],
            Field::Text {
                expr: Some(true),
                ..
            }
        ));
        let f = form(&l, 9, &[], &[], &[]);
        assert!(matches!(&f.fields[3], Field::Choice { sel: 2, .. }));
        let f = form(&l, 18, &[], &[], &[]);
        assert_eq!(value(&f.fields[2]), "1,2");
        let f = form(&l, 19, &[], &[], &[]);
        assert_eq!(value(&f.fields[0]), "Math");
        assert_eq!(form(&l, 7, &[], &[], &[]).header, "end if");
    }

    /// Editing setProperty's fields (probe: Value 75, then the Expression boxes).
    #[test]
    fn set_property_edits() {
        let l = split("setProperty(\"_root.mc\", _alpha, 50);\n");
        let mut f = form(&l, 0, &[], &[], &[]);
        if let Field::Text { value, .. } = &mut f.fields[2] {
            *value = "75".into();
        }
        assert_eq!(emit(&f), "setProperty(\"_root.mc\", _alpha, 75);");
        if let Field::Text { expr, .. } = &mut f.fields[1] {
            *expr = Some(true);
        }
        assert_eq!(emit(&f), "setProperty(_root.mc, _alpha, 75);");
        if let Field::Text { expr, .. } = &mut f.fields[2] {
            *expr = Some(false);
        }
        assert_eq!(emit(&f), "setProperty(_root.mc, _alpha, \"75\");");
    }

    /// on: Release off, Roll Out on (probe).
    #[test]
    fn on_events() {
        let l = split("on (release) {\n}\n");
        let mut f = form(&l, 0, &[], &[], &[]);
        if let Field::Checks { options, .. } = &mut f.fields[0] {
            options[1].1 = false;
            options[5].1 = true;
        }
        assert_eq!(emit(&f), "on (rollOut) {");
    }

    /// Adding, deleting and moving as legacy 5.5 does.
    #[test]
    fn add_delete_move() {
        let v = |x: &[&str]| x.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let l = v(&["if (a) {", "}"]);
        // trace with the if selected: inside; stop with its } selected: after.
        let (l, s) = add(&l, Some(0), &v(&["trace(\"\");"]));
        assert_eq!(render(&l), "if (a) {\n\ttrace(\"\");\n}\n");
        assert_eq!(s, Some(1));
        let (l, _) = add(&l, Some(2), &v(&["stop();"]));
        assert_eq!(render(&l), "if (a) {\n\ttrace(\"\");\n}\nstop();\n");
        // ▲ three times, then ▼.
        let (l, s) = move_by(&l, 3, true).unwrap();
        assert_eq!(render(&l), "if (a) {\n\ttrace(\"\");\n\tstop();\n}\n");
        let (l, s) = move_by(&l, s, true).unwrap();
        assert_eq!(render(&l), "if (a) {\n\tstop();\n\ttrace(\"\");\n}\n");
        let (l, s) = move_by(&l, s, true).unwrap();
        assert_eq!(render(&l), "stop();\nif (a) {\n\ttrace(\"\");\n}\n");
        let (l, _) = move_by(&l, s, false).unwrap();
        assert_eq!(render(&l), "if (a) {\n\tstop();\n\ttrace(\"\");\n}\n");
        // else and else if on the if.
        let l = v(&["if (a) {", "}"]);
        let (l2, _) = add(&l, Some(0), &v(&["} else {"]));
        assert_eq!(render(&l2), "if (a) {\n} else {\n}\n");
        let (l3, _) = add(&l, Some(0), &v(&["} else if (not_set_yet) {"]));
        assert_eq!(render(&l3), "if (a) {\n} else if (not_set_yet) {\n}\n");
        // Delete the last statement: the one before is selected.
        let l = v(&["stop();", "if (a) {", "trace(\"x\");", "}", "play();"]);
        let (l, s) = delete(&l, 4).unwrap();
        assert_eq!(render(&l), "stop();\nif (a) {\n\ttrace(\"x\");\n}\n");
        assert_eq!(s, Some(3));
        // A block goes whole.
        let (l, s) = delete(&l, 1).unwrap();
        assert_eq!(render(&l), "stop();\n");
        assert_eq!(s, Some(0));
    }

    /// Object literals and for loops stay whole statements.
    #[test]
    fn expressions_with_braces() {
        let l = split("var o = {a: 1, b: {c: 2}};\nfor (i = 0; i < 3; i++) {\n\tf();\n}\n");
        assert_eq!(l[0], "var o = {a: 1, b: {c: 2}};");
        assert_eq!(l[1], "for (i = 0; i < 3; i++) {");
        assert_eq!(l.len(), 4);
    }

    /// The defaults legacy 5.5 adds.
    #[test]
    fn defaults() {
        let n = |id: &str| Node {
            name: id.into(),
            id: Some(id.into()),
            text: Some(String::new()),
            ..Node::default()
        };
        assert_eq!(added(&n("goto")), ["gotoAndPlay(1);"]);
        assert_eq!(added(&n("loadMovie")), ["loadMovieNum(\"\", 0);"]);
        assert_eq!(added(&n("if")), ["if (not_set_yet) {", "}"]);
        let stop = Node {
            name: "stop".into(),
            text: Some("stop();\\n".replace("\\n", "\n")),
            ..Node::default()
        };
        assert_eq!(added(&stop), ["stop();"]);
    }
}
