//! The Actions panel's toolbox and its Add (+) menu: legacy 5.5's own categories of actions (Global
//! Functions, ActionScript 2.0 Classes, Statements, …), read from legacy 5.5's
//! `ActionsPanel/ActionScript_1_2/ActionsPanel.xml` or `ActionsPanel/ActionScript_3/
//! ActionsPanel_3.xml` in SplashCraft's settings folder (legacy 5.5's files, not shipped); without
//! them, SplashCraft's own ([`crate::as_api`]): global functions and properties, statements,
//! operators, directives, and the classes by package with their members.
//!
//! Each entry's `text` is what it inserts; `% … %` marks the parameters' hint, which is left
//! out, the cursor put where it was (`getProperty(% target, property %)` inserts
//! `getProperty()` with the cursor between the parentheses).

use std::sync::Mutex;

/// A toolbox folder or entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub tip: String,
    /// What the entry inserts (folders have none).
    pub text: Option<String>,
    /// Legacy 5.5's `id`: the entries Script Assist has its own form for (`goto`, `if`, …).
    pub id: Option<String>,
    /// Its Esc shortcut key (`gp`: Esc, G, P inserts it), legacy 5.5's `quickey`.
    pub quickey: Option<String>,
    pub children: Vec<Node>,
}

/// An element's entries: a folder or an entry, or the contents of an `<ifmode>` for
/// Script Assist on (`assist`) or off and of an `<ifdef>` (every feature is on).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn nodes(e: &ide_xfl::xml::Element, assist: bool) -> Vec<Node> {
    let kids = |e: &ide_xfl::xml::Element| -> Vec<Node> {
        e.children
            .iter()
            .flat_map(|c| match c {
                ide_xfl::xml::Node::Element(c) => nodes(c, assist),
                _ => Vec::new(),
            })
            .collect()
    };
    match e.name.as_str() {
        "ifmode" => {
            let on = e.attr("mode") == Some("SCRIPT_ASSIST_ON");
            if on == assist { kids(e) } else { Vec::new() }
        }
        "ifdef" => kids(e),
        "folder" => vec![Node {
            name: e.attr("name").unwrap_or_default().to_owned(),
            tip: e.attr("tiptext").unwrap_or_default().to_owned(),
            text: None,
            id: None,
            quickey: None,
            children: merged(kids(e).into_iter()),
        }],
        "action" | "string" => {
            let Some(name) = e.attr("name") else {
                return Vec::new();
            };
            let mut text = e.attr("text").unwrap_or_default().replace("\\n", "\n");
            if e.attr("type") == Some("procedure") && !text.ends_with(';') {
                text.push(';');
            }
            vec![Node {
                name: name.to_owned(),
                tip: e.attr("tiptext").unwrap_or_default().to_owned(),
                text: Some(text),
                id: e.attr("id").map(str::to_owned),
                quickey: e.attr("quickey").map(str::to_owned),
                children: Vec::new(),
            }]
        }
        _ => Vec::new(),
    }
}

fn load(as3: bool, assist: bool) -> Vec<Node> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = crate::spelling::config_dir().map(|d| d.join("ActionsPanel")) {
        let f = if as3 {
            dir.join("ActionScript_3/ActionsPanel_3.xml")
        } else {
            dir.join("ActionScript_1_2/ActionsPanel.xml")
        };
        if let Ok(b) = std::fs::read(f)
            && let Ok(x) = ide_xfl::xml::parse(&b)
            && let Some(p) = x.child("actionspanel")
        {
            return merged(p.children.iter().flat_map(|c| match c {
                ide_xfl::xml::Node::Element(c) => nodes(c, assist),
                _ => Vec::new(),
            }));
        }
    }
    let _ = assist;
    let mut list = built_in(as3);
    let codes = if as3 { QUICKEYS_3 } else { QUICKEYS_2 };
    give_quickeys(&mut list, codes);
    list
}

/// Legacy 5.5's Esc shortcut keys (its toolbox files' `quickey`s), by entry name, for SplashCraft's
/// own toolbox.
const QUICKEYS_2: &[(&str, &str)] = &[
    ("onClipEvent", "oc"),
    ("on", "on"),
    ("setProperty", "sp"),
    ("duplicateMovieClip", "dm"),
    ("removeMovieClip", "rm"),
    ("startDrag", "dr"),
    ("stopDrag", "sd"),
    ("gotoAndPlay", "gp"),
    ("gotoAndStop", "gs"),
    ("nextFrame", "nf"),
    ("prevFrame", "pf"),
    ("nextScene", "ns"),
    ("prevScene", "ps"),
    ("play", "pl"),
    ("stop", "st"),
    ("stopAllSounds", "ss"),
    ("getURL", "gu"),
    ("loadMovie", "lm"),
    ("unloadMovie", "um"),
    ("loadVariables", "lv"),
    ("loadMovieNum", "ln"),
    ("loadVariablesNum", "vn"),
    ("unloadMovieNum", "un"),
    ("fscommand", "fs"),
    ("print", "pr"),
    ("printAsBitmap", "pb"),
    ("printNum", "pn"),
    ("printAsBitmapNum", "bn"),
    ("trace", "tr"),
    ("with", "wt"),
    ("delete", "de"),
    ("var", "vr"),
    ("if", "if"),
    ("else", "el"),
    ("else if", "ei"),
    ("while", "wh"),
    ("do while", "do"),
    ("for", "fr"),
    ("for..in", "fi"),
    ("break", "br"),
    ("continue", "co"),
    ("switch", "sw"),
    ("case", "ce"),
    ("default", "dt"),
    ("try", "ty"),
    ("catch", "ch"),
    ("finally", "fy"),
    ("throw", "th"),
    ("class", "cl"),
    ("interface", "it"),
    ("import", "ip"),
    ("function", "fn"),
    ("return", "rt"),
    ("#initclip", "ic"),
    ("#endinitclip", "ec"),
    ("#include", "in"),
    ("toggleHighQuality", "tq"),
    ("tellTarget", "tt"),
    ("ifFrameLoaded", "il"),
    ("call", "ca"),
];
const QUICKEYS_3: &[(&str, &str)] = &[
    ("trace", "tr"),
    ("break", "br"),
    ("case", "ce"),
    ("continue", "co"),
    ("default", "dt"),
    ("do..while", "do"),
    ("else", "el"),
    ("for", "fr"),
    ("for..in", "fi"),
    ("if", "if"),
    ("return", "rt"),
    ("switch", "sw"),
    ("throw", "th"),
    ("try", "ty"),
    ("catch", "ch"),
    ("finally", "fy"),
    ("while", "wh"),
    ("with", "wt"),
    ("class", "cl"),
    ("function", "fn"),
    ("var", "vr"),
];

/// Each entry named in `codes` given its code (the first entry of a name only: a class's
/// `play` method is not the global one).
fn give_quickeys(list: &mut [Node], codes: &'static [(&'static str, &'static str)]) {
    fn walk(list: &mut [Node], codes: &[(&str, &'static str)], done: &mut Vec<&'static str>) {
        for n in list {
            if n.text.is_none() {
                walk(&mut n.children, codes, done);
            } else if let Some(&(_, code)) = codes.iter().find(|(name, _)| *name == n.name)
                && !done.contains(&code)
            {
                n.quickey = Some(code.to_owned());
                done.push(code);
            }
        }
    }
    walk(list, codes, &mut Vec::new());
}

/// The entry an Esc shortcut key (two letters, case ignored) gives, if any.
pub fn by_quickey(as3: bool, code: &str) -> Option<&'static Node> {
    fn find<'a>(list: &'a [Node], code: &str) -> Option<&'a Node> {
        list.iter().find_map(|n| {
            if n.quickey
                .as_deref()
                .is_some_and(|q| q.eq_ignore_ascii_case(code))
            {
                Some(n)
            } else {
                find(&n.children, code)
            }
        })
    }
    find(toolbox_for(as3, false), code)
}

fn folder(name: &str, children: Vec<Node>) -> Node {
    Node {
        name: name.to_owned(),
        children,
        ..Node::default()
    }
}

fn entry(name: &str, tip: &str, text: String) -> Node {
    Node {
        name: name.to_owned(),
        tip: tip.to_owned(),
        text: Some(text),
        ..Node::default()
    }
}

/// Statements, operators or directives as entries.
fn entries(list: &[crate::as_api::Entry]) -> Vec<Node> {
    list.iter()
        .map(|(n, t, tip)| entry(n, tip, (*t).to_owned()))
        .collect()
}

/// A member's toolbox entry, in its class `class`.
fn member_entry(class: &str, m: &crate::as_api::Member) -> Node {
    use crate::as_api::Kind;
    let p = m.param_names();
    let args = if p.is_empty() {
        "()".to_owned()
    } else {
        format!("(% {p} %)")
    };
    let owner = if m.is_static {
        class.to_owned()
    } else {
        String::new()
    };
    let text = match m.kind {
        Kind::Constructor => format!("new {class}{args}"),
        Kind::Method => format!("{owner}.{}{args}", m.name),
        Kind::Property | Kind::Constant => format!("{owner}.{}", m.name),
        Kind::Handler => format!(".{} = function({p}) {{\n\t%%\n}};", m.name),
        Kind::Event => format!(".addEventListener(\"{}\", % listener %);", m.name),
    };
    let tip = if m.doc.is_empty() {
        m.signature()
    } else {
        format!("{} ({})", m.doc, m.signature())
    };
    entry(&m.name, &tip, text)
}

/// A class's folder: its constructor, then its members by kind.
fn class_folder(c: &crate::as_api::Class) -> Node {
    use crate::as_api::Kind;
    let mut kids: Vec<Node> = c
        .members
        .iter()
        .filter(|m| m.kind == Kind::Constructor)
        .map(|m| member_entry(&c.name, m))
        .collect();
    for (title, kinds) in [
        ("Methods", &[Kind::Method][..]),
        ("Properties", &[Kind::Property]),
        ("Constants", &[Kind::Constant]),
        ("Events", &[Kind::Event]),
        ("Event Handlers", &[Kind::Handler]),
    ] {
        let mut list: Vec<&crate::as_api::Member> = c
            .members
            .iter()
            .filter(|m| kinds.contains(&m.kind))
            .collect();
        list.sort_by_key(|m| m.name.to_lowercase());
        if !list.is_empty() {
            kids.push(folder(
                title,
                list.into_iter().map(|m| member_entry(&c.name, m)).collect(),
            ));
        }
    }
    Node {
        tip: c.doc.clone(),
        ..folder(&c.name, kids)
    }
}

/// The language folders: statements, operators, directives.
fn language(as3: bool) -> Vec<Node> {
    let sub = |list: Vec<(&str, Vec<crate::as_api::Entry>)>| {
        list.into_iter()
            .map(|(n, l)| folder(n, entries(&l)))
            .collect::<Vec<_>>()
    };
    vec![
        folder("Statements", sub(crate::as_api::statements(as3))),
        folder("Operators", sub(crate::as_api::operators(as3))),
        folder(
            "Compiler Directives",
            entries(&crate::as_api::directives(as3)),
        ),
    ]
}

/// SplashCraft's own toolbox, from [`crate::as_api`].
fn built_in(as3: bool) -> Vec<Node> {
    use crate::as_api::Kind;
    let api = crate::as_api::api(as3);
    let global = |pkg: &str, functions: bool| -> Vec<Node> {
        let mut list: Vec<&crate::as_api::Member> = api
            .globals
            .iter()
            .filter(|(p, m)| p == pkg && (m.kind == Kind::Method) == functions)
            .map(|(_, m)| m)
            .collect();
        list.sort_by_key(|m| m.name.to_lowercase());
        let list_void: Vec<bool> = list
            .iter()
            .map(|m| m.kind == Kind::Method && m.ty == "Void")
            .collect();
        list.into_iter()
            .map(|m| member_entry("", m))
            .map(|mut n| {
                // A global is inserted bare (`trace()`, `_root`); one returning nothing as a
                // statement, as legacy 5.5's procedures (`gotoAndPlay();` and a new line).
                if let Some(t) = &mut n.text {
                    *t = t.trim_start_matches('.').to_owned();
                }
                n
            })
            .zip(list_void.iter())
            .map(|(mut n, &void)| {
                if void && let Some(t) = &mut n.text {
                    t.push_str(";\n");
                }
                n
            })
            .collect()
    };
    // Packages in order, the top level first.
    let mut packages: Vec<&str> = api.classes.iter().map(|c| c.package.as_str()).collect();
    packages.extend(api.globals.iter().map(|(p, _)| p.as_str()));
    packages.sort();
    packages.dedup();
    let classes_of = |pkg: &str| -> Vec<Node> {
        api.classes
            .iter()
            .filter(|c| c.package == pkg)
            .map(class_folder)
            .collect()
    };
    if as3 {
        let mut out = Vec::new();
        let mut top = Vec::new();
        let f = global("", true);
        if !f.is_empty() {
            top.push(folder("Global Functions", f));
        }
        let c = global("", false);
        if !c.is_empty() {
            top.push(folder("Global Constants", c));
        }
        top.extend(classes_of(""));
        out.push(folder("Top Level", top));
        out.push(folder("Language Elements", language(true)));
        for pkg in packages.iter().filter(|p| !p.is_empty()) {
            let mut kids = global(pkg, true);
            kids.extend(global(pkg, false));
            kids.extend(classes_of(pkg));
            out.push(folder(pkg, kids));
        }
        out
    } else {
        let mut classes = classes_of("");
        for pkg in packages.iter().filter(|p| !p.is_empty()) {
            classes.push(folder(pkg, classes_of(pkg)));
        }
        let mut out = vec![
            folder("Global Functions", global("", true)),
            folder("Global Properties", global("", false)),
        ];
        out.extend(language(false));
        out.push(folder("ActionScript 2.0 Classes", classes));
        out
    }
}

/// Folders of the same name at one level made one (the file lists "ActionScript 2.0 Classes" twice;
/// legacy 5.5 shows it once, its contents together).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn merged(nodes: impl Iterator<Item = Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    for n in nodes {
        match out
            .iter_mut()
            .find(|o| o.text.is_none() && n.text.is_none() && o.name == n.name)
        {
            Some(o) => {
                let kids = std::mem::take(&mut o.children);
                o.children = merged(kids.into_iter().chain(n.children));
            }
            None => out.push(n),
        }
    }
    out
}

/// The toolbox with Script Assist on (`assist`: legacy 5.5's `SCRIPT_ASSIST_ON` entries, such as
/// one "goto" for gotoAndPlay and gotoAndStop) or off, read once (again after [`reload`]).
pub fn toolbox_for(as3: bool, assist: bool) -> &'static [Node] {
    let mut l = LISTS.lock().unwrap_or_else(|e| e.into_inner());
    l[usize::from(as3) * 2 + usize::from(assist)]
        .get_or_insert_with(|| Box::leak(load(as3, assist).into_boxed_slice()))
}

static LISTS: Mutex<[Option<&'static [Node]>; 4]> = Mutex::new([None; 4]);

/// Reload Code Hints: the toolbox files read again when next needed (the old lists are kept,
/// as the panel may still hold them; a reload is rare).
pub fn reload() {
    *LISTS.lock().unwrap_or_else(|e| e.into_inner()) = [None; 4];
}

/// An entry's insertion: its text without the `% … %` hints, and where the cursor goes
/// (chars from the start of the insertion: the first hint's place, else the end).
pub fn insertion(text: &str) -> (String, usize) {
    let mut out = String::new();
    let mut cursor = None;
    let mut rest = text;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        cursor.get_or_insert(out.chars().count());
        match rest[a + 1..].find('%') {
            Some(b) => rest = &rest[a + 1 + b + 1..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    let n = out.chars().count();
    (out, cursor.unwrap_or(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reload Code Hints: the toolbox and colour lists are read again (new lists, the same
    /// entries while the files are unchanged).
    #[test]
    fn reload_reads_again() {
        let a = toolbox_for(false, false);
        let w = crate::code_color::words(false) as *const _;
        reload();
        crate::code_color::reload();
        let b = toolbox_for(false, false);
        assert!(!std::ptr::eq(a, b));
        assert_eq!(a.len(), b.len());
        assert!(!std::ptr::eq(w, crate::code_color::words(false)));
    }

    /// Legacy 5.5's `<ifmode>` blocks: one set of entries with Script Assist on, the other off;
    /// `<ifdef>` blocks always (they were dropped before 2026-12-01).
    #[test]
    fn ifmode_and_ifdef() {
        let xml = br#"<folder name="Timeline Control">
            <ifmode mode="SCRIPT_ASSIST_ON"><action id="goto" name="goto" tiptext="Go"/></ifmode>
            <ifmode mode="SCRIPT_ASSIST_OFF">
              <action name="gotoAndPlay" text="gotoAndPlay(% frame %);\n"/>
            </ifmode>
            <ifdef mode="FEATURE_X"><string name="getTimer" text="getTimer()"/></ifdef>
            <action id="stop" name="stop" text="stop();\n"/>
        </folder>"#;
        let x = ide_xfl::xml::parse(xml).unwrap();
        let root = &x;
        let names = |assist: bool| -> Vec<String> {
            nodes(root, assist)[0]
                .children
                .iter()
                .map(|n| n.name.clone())
                .collect()
        };
        assert_eq!(names(true), ["goto", "getTimer", "stop"]);
        assert_eq!(names(false), ["gotoAndPlay", "getTimer", "stop"]);
        let on = nodes(root, true);
        assert_eq!(on[0].children[0].id.as_deref(), Some("goto"));
        assert_eq!(
            nodes(root, false)[0].children[0].text.as_deref(),
            Some("gotoAndPlay(% frame %);\n")
        );
    }

    #[test]
    fn same_folders_merged() {
        let f = |name: &str, kids: Vec<Node>| Node {
            name: name.into(),
            children: kids,
            ..Node::default()
        };
        let e = |name: &str| Node {
            name: name.into(),
            text: Some(name.into()),
            ..Node::default()
        };
        let m = merged(
            [
                f("A", vec![f("Core", vec![e("x")])]),
                f("B", vec![]),
                f("A", vec![f("Core", vec![e("y")]), e("z")]),
            ]
            .into_iter(),
        );
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].children.len(), 2);
        assert_eq!(m[0].children[0].children.len(), 2);
    }

    /// Esc shortcut keys on SplashCraft's own toolbox: the global function, not a class's method of
    /// the same name (Esc G P inserts `gotoAndPlay();`).
    #[test]
    fn built_in_quickeys() {
        fn find<'a>(list: &'a [Node], code: &str) -> Vec<&'a Node> {
            list.iter()
                .flat_map(|n| {
                    let mut v = find(&n.children, code);
                    if n.quickey.as_deref() == Some(code) {
                        v.insert(0, n);
                    }
                    v
                })
                .collect()
        }
        let mut list = built_in(false);
        give_quickeys(&mut list, QUICKEYS_2);
        let gp = find(&list, "gp");
        assert_eq!(gp.len(), 1);
        assert_eq!(gp[0].name, "gotoAndPlay");
        assert_eq!(
            insertion(gp[0].text.as_deref().unwrap()).0,
            "gotoAndPlay();\n"
        );
        assert_eq!(find(&list, "pl").len(), 1);
        assert_eq!(
            insertion(find(&list, "st")[0].text.as_deref().unwrap()).0,
            "stop();\n"
        );
        assert_eq!(find(&list, "if")[0].name, "if");
        let mut list = built_in(true);
        give_quickeys(&mut list, QUICKEYS_3);
        assert_eq!(find(&list, "tr")[0].name, "trace");
    }

    #[test]
    fn hints_left_out() {
        assert_eq!(
            insertion("getProperty(% target, property %)"),
            ("getProperty()".into(), 12)
        );
        assert_eq!(
            insertion("on (% event %) {\n}\n"),
            ("on () {\n}\n".into(), 4)
        );
        assert_eq!(insertion(".length"), (".length".into(), 7));
    }

    /// Without legacy 5.5's files: SplashCraft's toolbox, classes by package with their members.
    #[test]
    fn built_in_toolbox() {
        let find = |nodes: &[Node], name: &str| -> Option<Node> {
            nodes.iter().find(|n| n.name == name).cloned()
        };
        let as2 = built_in(false);
        let names: Vec<&str> = as2.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Global Functions",
                "Global Properties",
                "Statements",
                "Operators",
                "Compiler Directives",
                "ActionScript 2.0 Classes"
            ]
        );
        let classes = find(&as2, "ActionScript 2.0 Classes").unwrap();
        let mc = find(&classes.children, "MovieClip").unwrap();
        let methods = find(&mc.children, "Methods").unwrap();
        let goto = find(&methods.children, "gotoAndPlay").unwrap();
        assert_eq!(goto.text.as_deref(), Some(".gotoAndPlay(% frame %)"));
        let handlers = find(&mc.children, "Event Handlers").unwrap();
        assert!(find(&handlers.children, "onEnterFrame").is_some());
        let geom = find(&classes.children, "flash.geom").unwrap();
        let point = find(&geom.children, "Point").unwrap();
        assert!(
            point.children[0]
                .text
                .as_deref()
                .unwrap()
                .starts_with("new Point(")
        );
        let trace = find(&find(&as2, "Global Functions").unwrap().children, "trace").unwrap();
        assert_eq!(
            insertion(trace.text.as_deref().unwrap()),
            ("trace();\n".into(), 6)
        );
        let as3 = built_in(true);
        assert_eq!(as3[0].name, "Top Level");
        assert_eq!(as3[1].name, "Language Elements");
    }
}
