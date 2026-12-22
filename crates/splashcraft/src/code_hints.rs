//! The Actions panel's code hints, from legacy 5.5's own data: `ActionsPanel/ActionScript_1_2/
//! ActionsPanel.xml` or `ActionsPanel/ActionScript_3/ActionsPanel_3.xml` in SplashCraft's settings
//! folder (legacy 5.5's files, not shipped), the same files the toolbox reads; without them,
//! SplashCraft's own API data ([`crate::as_api`]).
//!
//! As legacy 5.5 3 user guide describes them ("Use code hints"):
//! - **Menu-style**: typing `.` after a name of known class lists the class's methods and
//!   properties (`<string object="MovieClip" text=".gotoAndPlay(% frame %)">`; in AS3 the
//!   ancestors' too, from the class folder's `asAncestors`). Up/Down move, Enter, Tab or a
//!   double-click insert, Escape closes; the list narrows to what is typed after the dot.
//! - **Tooltip-style**: typing `(` after a function or method shows its syntax; Escape or the
//!   closing `)` dismisses it. Overloads (`text2`, several entries) show one at a time,
//!   Ctrl+Left and Ctrl+Right switch.
//! - A name's class comes from strict typing (`var foo:Array`, a parameter `p:MovieClip`), a
//!   comment (`// MovieClip theMC;`) or its suffix (`<typeinfo pattern="*_mc"
//!   object="MovieClip">`, `_root`, `_level*`).
//! - Show Code Hint (Ctrl+Space, the toolbar, the panel menu) shows the hint for the cursor's
//!   place.
//!
//! Legacy 5.5's popups themselves weren't seen (none came up over VNC), so their look is
//! SplashCraft's.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A class member a menu-style hint lists.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub name: String,
    /// Its syntax without the dot and `%` marks (`gotoAndPlay(frame)`, `_x`).
    pub syntax: String,
    pub tip: String,
}

impl Member {
    pub fn is_method(&self) -> bool {
        self.syntax.contains('(')
    }
}

/// The hint data of one ActionScript version.
#[derive(Debug, Default)]
pub struct Hints {
    /// `typeinfo` patterns and their classes.
    suffixes: Vec<(String, String)>,
    /// A class (its `object` id: `MovieClip`, `[flash.display.MovieClip]`) and its members.
    members: HashMap<String, Vec<Member>>,
    /// A class's ancestors (AS3), nearest first.
    ancestors: HashMap<String, Vec<String>>,
    /// A class name as typed (`MovieClip`) and its id.
    classes: HashMap<String, String>,
    /// A global function and its syntaxes (`trace(message)`).
    calls: HashMap<String, Vec<String>>,
}

/// An entry's text as syntax: the `% … %` marks and a statement's `;` and line end dropped.
fn syntax(text: &str) -> String {
    let t = text.replace("\\n", "\n");
    let t = t.trim_end().trim_end_matches(';');
    let mut out = String::new();
    let mut rest = t;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        rest = &rest[a + 1..];
        let b = rest.find('%').unwrap_or(rest.len());
        out.push_str(rest[..b].trim());
        rest = rest.get(b + 1..).unwrap_or("");
    }
    out.push_str(rest);
    out.trim_start_matches('.').to_owned()
}

/// `flash.display:Sprite` (an `asAncestors` entry) as a class id.
fn ancestor_id(a: &str) -> String {
    match a.split_once(':') {
        Some((pkg, name)) => format!("[{pkg}.{name}]"),
        None => a.to_owned(),
    }
}

impl Hints {
    /// Reads an `ActionsPanel` file's root.
    pub fn parse(root: &ide_xfl::xml::Element) -> Self {
        let mut h = Hints::default();
        root.walk(&mut |e| match e.name.as_str() {
            "typeinfo" => {
                if let (Some(p), Some(o)) = (e.attr("pattern"), e.attr("object")) {
                    h.suffixes.push((p.to_owned(), o.to_owned()));
                }
            }
            "package" => {
                if let (Some(p), Some(kids)) = (e.attr("name"), e.attr("children")) {
                    for k in kids.split(',').map(str::trim).filter(|k| !k.is_empty()) {
                        h.classes.insert(k.to_owned(), format!("[{p}.{k}]"));
                    }
                }
            }
            "folder" => {
                if let Some(id) = e.attr("id") {
                    if let Some(a) = e.attr("asAncestors") {
                        h.ancestors
                            .insert(id.to_owned(), a.split(',').map(ancestor_id).collect());
                    }
                    if let Some(short) = id.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                        let name = short.rsplit('.').next().unwrap_or(short);
                        h.classes
                            .entry(name.to_owned())
                            .or_insert_with(|| id.to_owned());
                    }
                }
            }
            "string" | "action" => {
                let (Some(name), Some(text)) = (e.attr("name"), e.attr("text")) else {
                    return;
                };
                let tip = e.attr("tiptext").unwrap_or_default().to_owned();
                match e.attr("object") {
                    Some(o) if text.starts_with('.') => {
                        let list = h.members.entry(o.to_owned()).or_default();
                        if !list.iter().any(|m| m.name == name) {
                            list.push(Member {
                                name: name.to_owned(),
                                syntax: syntax(text),
                                tip,
                            });
                        }
                        let o = o.to_owned();
                        if !o.starts_with('[') {
                            h.classes.entry(o.clone()).or_insert(o);
                        }
                    }
                    None if text.starts_with(name) && text[name.len()..].starts_with('(') => {
                        let list = h.calls.entry(name.to_owned()).or_default();
                        for t in std::iter::once(text).chain(e.attr("text2")) {
                            let s = syntax(t);
                            if !list.contains(&s) {
                                list.push(s);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        });
        h
    }

    /// The hints for SplashCraft's own API data: classes by name (AS3 ids `[pkg.Name]`),
    /// their members and ancestors, global functions and constructors as calls, a class's
    /// name typed as itself (`Math.`), and AS2's conventional suffixes (`*_mc`).
    pub fn from_api(api: &crate::as_api::Api) -> Self {
        use crate::as_api::Kind;
        let id = |c: &crate::as_api::Class| {
            if api.as3 {
                format!("[{}]", c.qname())
            } else {
                c.qname()
            }
        };
        let mut h = Hints::default();
        for c in &api.classes {
            let cid = id(c);
            h.classes.insert(c.name.clone(), cid.clone());
            h.classes.insert(c.qname(), cid.clone());
            h.suffixes.push((c.name.clone(), c.name.clone()));
            let ancestors: Vec<String> = api.ancestors(c).into_iter().map(id).collect();
            if !ancestors.is_empty() {
                h.ancestors.insert(cid.clone(), ancestors);
            }
            let mut list = Vec::new();
            for m in &c.members {
                let syntax = match m.kind {
                    Kind::Constructor => {
                        h.calls.entry(c.name.clone()).or_default().push(format!(
                            "{}({})",
                            c.name,
                            m.param_names()
                        ));
                        continue;
                    }
                    Kind::Method | Kind::Handler => format!("{}({})", m.name, m.param_names()),
                    // Events are type strings, not members.
                    Kind::Event => continue,
                    _ => m.name.clone(),
                };
                let tip = if m.doc.is_empty() {
                    m.signature()
                } else {
                    format!("{} ({})", m.doc, m.signature())
                };
                list.push(Member {
                    name: m.name.clone(),
                    syntax,
                    tip,
                });
            }
            h.members.insert(cid, list);
        }
        for (_, m) in &api.globals {
            if m.kind == Kind::Method {
                h.calls.entry(m.name.clone()).or_default().push(format!(
                    "{}({})",
                    m.name,
                    m.param_names()
                ));
            }
        }
        if !api.as3 {
            for (suffix, class) in crate::as_api::AS2_SUFFIXES {
                h.suffixes.push((format!("*{suffix}"), (*class).to_owned()));
            }
            for name in ["_root", "_parent", "this"] {
                h.suffixes.push((name.to_owned(), "MovieClip".to_owned()));
            }
            h.suffixes
                .push(("_level*".to_owned(), "MovieClip".to_owned()));
        }
        h
    }

    /// The members of class `id` and its ancestors, alphabetical, each name once.
    pub fn members_of(&self, id: &str) -> Vec<Member> {
        let mut out: Vec<Member> = Vec::new();
        let chain = std::iter::once(id.to_owned())
            .chain(self.ancestors.get(id).into_iter().flatten().cloned());
        for c in chain {
            for m in self.members.get(&c).into_iter().flatten() {
                if !out.iter().any(|o| o.name == m.name) {
                    out.push(m.clone());
                }
            }
        }
        out.sort_by_key(|m| m.name.to_lowercase());
        out
    }

    /// The class of `name` in `src`: strict typing, a comment, else its suffix.
    pub fn class_of(&self, src: &str, name: &str) -> Option<String> {
        let typed = declared(src, name).or_else(|| commented(src, name));
        if let Some(t) = typed {
            return self.classes.get(&t).cloned().or(Some(t));
        }
        self.suffixes.iter().find_map(|(p, o)| {
            let hit = match (p.strip_prefix('*'), p.strip_suffix('*')) {
                (Some(suffix), _) => name.ends_with(suffix) && name.len() > suffix.len(),
                (_, Some(prefix)) => name.starts_with(prefix),
                _ => name == p,
            };
            hit.then(|| self.classes.get(o).cloned().unwrap_or_else(|| o.clone()))
        })
    }

    /// The syntaxes `callee` (`trace`, `my_mc.gotoAndPlay`) has, as a tooltip shows them.
    pub fn calls_of(&self, src: &str, callee: &str) -> Vec<String> {
        match callee.rsplit_once('.') {
            Some((obj, method)) => {
                let Some(id) = self.class_of(src, obj) else {
                    return Vec::new();
                };
                let short = id
                    .trim_matches(['[', ']'])
                    .rsplit('.')
                    .next()
                    .unwrap_or(&id)
                    .to_owned();
                self.members_of(&id)
                    .into_iter()
                    .filter(|m| m.name == method && m.is_method())
                    .map(|m| format!("{short}.{}", m.syntax))
                    .collect()
            }
            None => self.calls.get(callee).cloned().unwrap_or_default(),
        }
    }
}

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// `name:Type` in `src` (a `var` or a parameter).
fn declared(src: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(i) = src[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        let before = src[..at].chars().next_back();
        if before.is_some_and(ident) {
            continue;
        }
        let rest = src[from..].trim_start();
        if let Some(t) = rest.strip_prefix(':') {
            let t = t.trim_start();
            let ty: String = t.chars().take_while(|&c| ident(c) || c == '.').collect();
            if !ty.is_empty() {
                return Some(ty.rsplit('.').next().unwrap_or(&ty).to_owned());
            }
        }
    }
    None
}

/// `// Type name;` in `src`.
fn commented(src: &str, name: &str) -> Option<String> {
    for c in src.split("//").skip(1) {
        let line = c.lines().next().unwrap_or("");
        for decl in line.split(';') {
            let mut w = decl.split_whitespace();
            if let (Some(t), Some(n), None) = (w.next(), w.next(), w.next())
                && n == name
            {
                return Some(t.to_owned());
            }
        }
    }
    None
}

/// What the cursor's place can show.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// After `name.` (and maybe the start of a member): the members of `class`, the typed
    /// part starting at char `from`.
    Members { class: String, from: usize },
    /// Inside the parentheses of a call to `callee` opened at char `open`.
    Call { callee: String, open: usize },
}

/// The hint place at char `cursor` of `src`.
pub fn place(hints: &Hints, src: &str, cursor: usize) -> Option<Place> {
    let chars: Vec<char> = src.chars().collect();
    let cursor = cursor.min(chars.len());
    let mut p = cursor;
    while p > 0 && ident(chars[p - 1]) {
        p -= 1;
    }
    if p > 0 && chars[p - 1] == '.' {
        let end = p - 1;
        let mut s = end;
        while s > 0 && ident(chars[s - 1]) {
            s -= 1;
        }
        let name: String = chars[s..end].iter().collect();
        if !name.is_empty()
            && let Some(class) = hints.class_of(src, &name)
        {
            return Some(Place::Members { class, from: p });
        }
    }
    // An open parenthesis before the cursor, on this statement.
    let mut depth = 0;
    let mut i = cursor;
    while i > 0 {
        i -= 1;
        match chars[i] {
            ')' => depth += 1,
            '(' if depth == 0 => {
                let mut s = i;
                while s > 0 && (ident(chars[s - 1]) || chars[s - 1] == '.') {
                    s -= 1;
                }
                let callee: String = chars[s..i].iter().collect();
                return (!callee.is_empty()).then_some(Place::Call { callee, open: i });
            }
            '(' => depth -= 1,
            ';' | '{' | '}' => return None,
            _ => {}
        }
    }
    None
}

static CACHE: Mutex<[Option<Arc<Hints>>; 2]> = Mutex::new([None, None]);

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn load(as3: bool) -> Hints {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = crate::spelling::config_dir().map(|d| d.join("ActionsPanel")) {
        let f = if as3 {
            dir.join("ActionScript_3/ActionsPanel_3.xml")
        } else {
            dir.join("ActionScript_1_2/ActionsPanel.xml")
        };
        if let Ok(b) = std::fs::read(f)
            && let Ok(x) = ide_xfl::xml::parse(&b)
        {
            return Hints::parse(&x);
        }
    }
    Hints::from_api(crate::as_api::api(as3))
}

/// The hints for ActionScript 3.0 (`as3`) or 1.0/2.0, read once (again after [`reload`]).
pub fn hints(as3: bool) -> Arc<Hints> {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c[usize::from(as3)]
        .get_or_insert_with(|| Arc::new(load(as3)))
        .clone()
}

/// Reload Code Hints: the files read again when next needed.
pub fn reload() {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *c = [None, None];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn as2() -> Hints {
        let x = ide_xfl::xml::parse(
            br#"<actionspanel><folder name="Global">
            <action name="trace" text="trace(% message %);\n"/>
            <action name="gotoAndPlay" text="gotoAndPlay(% frame %);\n" text2="gotoAndPlay(% scene, frame %);\n"/>
            </folder><folder name="MovieClip" id="MovieClip">
            <string name="gotoAndPlay" object="MovieClip" text=".gotoAndPlay(% frame %)" tiptext="Go"/>
            <string name="_x" object="MovieClip" text="._x"/>
            <string name="attachMovie" object="MovieClip" text=".attachMovie(% id, name, depth %)"/>
            </folder><string name="push" object="Array" text=".push(% value %)"/>
            <codehints><typeinfo pattern="*_mc" object="MovieClip"/>
            <typeinfo pattern="_level*" object="MovieClip"/><typeinfo pattern="_root" object="MovieClip"/>
            </codehints></actionspanel>"#,
        )
        .unwrap();
        Hints::parse(&x)
    }

    #[test]
    fn members_by_suffix_typing_and_comment() {
        let h = as2();
        let names = |src: &str| match place(&h, src, src.chars().count()) {
            Some(Place::Members { class, from }) => (
                class,
                from,
                h.members_of(&h.class_of(src, "x").unwrap_or_default())
                    .len(),
            ),
            other => panic!("{other:?}"),
        };
        assert_eq!(names("my_mc.").0, "MovieClip");
        assert_eq!(names("_root.").0, "MovieClip");
        assert_eq!(names("_level0.").0, "MovieClip");
        assert_eq!(names("var a:Array = [];\na.").0, "Array");
        assert_eq!(names("// MovieClip theMC;\ntheMC.go").0, "MovieClip");
        assert_eq!(names("my_mc.go").1, 6);
        assert_eq!(place(&h, "plain.", 6), None);
        let list: Vec<String> = h
            .members_of("MovieClip")
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(list, ["_x", "attachMovie", "gotoAndPlay"]);
        assert_eq!(h.members_of("MovieClip")[2].syntax, "gotoAndPlay(frame)");
    }

    #[test]
    fn calls_show_their_syntax() {
        let h = as2();
        let src = "trace(1 + (2), ";
        assert_eq!(
            place(&h, src, src.len()),
            Some(Place::Call {
                callee: "trace".into(),
                open: 5
            })
        );
        assert_eq!(h.calls_of(src, "trace"), ["trace(message)"]);
        assert_eq!(
            h.calls_of("", "gotoAndPlay"),
            ["gotoAndPlay(frame)", "gotoAndPlay(scene, frame)"]
        );
        assert_eq!(
            h.calls_of("", "my_mc.gotoAndPlay"),
            ["MovieClip.gotoAndPlay(frame)"]
        );
        assert_eq!(place(&h, "f(a); b", 7), None);
    }

    #[test]
    fn as3_ancestors_and_packages() {
        let x = ide_xfl::xml::parse(
            br#"<actionspanel><folder name="MovieClip" id="[flash.display.MovieClip]" asAncestors="flash.display:Sprite,Object">
            <string name="gotoAndPlay" object="[flash.display.MovieClip]" text=".gotoAndPlay(%frame:Object[,scene:String=null]%):void"/>
            </folder><folder name="Sprite" id="[flash.display.Sprite]">
            <string name="startDrag" object="[flash.display.Sprite]" text=".startDrag(%lockCenter:Boolean=false%):void"/>
            </folder><codehints><package name="flash.display" children="MovieClip,Sprite"/>
            <typeinfo pattern="*_mc" object="flash.display.MovieClip"/></codehints></actionspanel>"#,
        )
        .unwrap();
        let h = Hints::parse(&x);
        let src = "var m:MovieClip;\nm.";
        let Some(Place::Members { class, .. }) = place(&h, src, src.chars().count()) else {
            panic!()
        };
        assert_eq!(class, "[flash.display.MovieClip]");
        let list: Vec<String> = h.members_of(&class).into_iter().map(|m| m.syntax).collect();
        assert_eq!(
            list,
            [
                "gotoAndPlay(frame:Object[,scene:String=null]):void",
                "startDrag(lockCenter:Boolean=false):void"
            ]
        );
        assert_eq!(
            h.calls_of(src, "m.gotoAndPlay"),
            ["MovieClip.gotoAndPlay(frame:Object[,scene:String=null]):void"]
        );
    }

    /// Without legacy 5.5's files: hints from SplashCraft's API data.
    #[test]
    fn built_in_hints() {
        let h = Hints::from_api(crate::as_api::api(false));
        assert_eq!(h.class_of("", "ball_mc").as_deref(), Some("MovieClip"));
        assert_eq!(h.class_of("", "Math").as_deref(), Some("Math"));
        let m = h.members_of("MovieClip");
        assert!(m.iter().any(|m| m.syntax == "gotoAndPlay(frame)"));
        assert_eq!(h.calls_of("", "trace"), ["trace(value)"]);
        assert_eq!(h.calls_of("var p:Point;", "p.add"), ["Point.add(v)"]);
    }
}
