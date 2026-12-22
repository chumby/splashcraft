//! SplashCraft's own ActionScript API data for the Actions panel, used when legacy 5.5's
//! `ActionsPanel` files aren't in the settings folder: the toolbox and Add menu
//! ([`crate::actions_toolbox`]), code hints ([`crate::code_hints`]) and the coloured words
//! ([`crate::code_color`]).
//!
//! - ActionScript 1.0 and 2.0: as2c's intrinsic class declarations (`compilers/as2c/std*`,
//!   built into the as2c library), legacy 5.5 8 set.
//! - ActionScript 3.0: `actions/as3/*.as` (SplashCraft's, original work), one file per
//!   package, in the same declaration style plus `event name:Class;` lines.
//!
//! Both are read by one line parser: `package p {`, `[intrinsic] [dynamic] class Name
//! [extends Base] [implements …] {`, `interface Name {`, members `[static] var|const|function
//! …;`, `event …;`, `}`; a `// …` line right before a class or member is its description.
//! The statements, operators and directives are listed here.

use std::sync::OnceLock;

/// What a member is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Constructor,
    Method,
    Property,
    Constant,
    /// An event the class dispatches (AS3), by its type string.
    Event,
    /// An AS2 event handler (a method named `onSomething`, assigned a function).
    Handler,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub name: String,
    pub kind: Kind,
    pub is_static: bool,
    /// The parameters, as declared (`frame:Object, scene:String = null`).
    pub params: String,
    /// The type, or a method's return type (empty for none).
    pub ty: String,
    pub doc: String,
}

impl Member {
    /// `name(params):ty`, `name:ty`.
    pub fn signature(&self) -> String {
        let ty = if self.ty.is_empty() {
            String::new()
        } else {
            format!(":{}", self.ty)
        };
        match self.kind {
            Kind::Constructor | Kind::Method | Kind::Handler => {
                format!("{}({}){ty}", self.name, self.params)
            }
            _ => format!("{}{ty}", self.name),
        }
    }

    /// The parameters' names only (`frame, scene`), as hints show them.
    pub fn param_names(&self) -> String {
        split_params(&self.params)
            .iter()
            .map(|p| {
                let p = p.trim();
                let p = p.split('=').next().unwrap_or(p).trim();
                p.split(':').next().unwrap_or(p).trim().to_owned()
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Splits a parameter list at its top-level commas.
fn split_params(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut depth, mut cur) = (0i32, String::new());
    for c in s.chars() {
        match c {
            '(' | '[' | '<' => depth += 1,
            ')' | ']' | '>' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Class {
    pub name: String,
    /// Dotted, empty for the top level.
    pub package: String,
    pub extends: Option<String>,
    pub interface: bool,
    pub doc: String,
    pub members: Vec<Member>,
}

impl Class {
    /// `flash.display.MovieClip`, or `MovieClip` at the top level.
    pub fn qname(&self) -> String {
        if self.package.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.package, self.name)
        }
    }
}

/// One ActionScript version's API.
#[derive(Debug, Clone, Default)]
pub struct Api {
    pub as3: bool,
    pub classes: Vec<Class>,
    /// Global (package-level) functions and properties, with their packages.
    pub globals: Vec<(String, Member)>,
}

impl Api {
    pub fn class(&self, name: &str) -> Option<&Class> {
        self.classes
            .iter()
            .find(|c| c.qname() == name)
            .or_else(|| self.classes.iter().find(|c| c.name == name))
    }

    /// A class's ancestors, nearest first.
    pub fn ancestors(&self, c: &Class) -> Vec<&Class> {
        let mut out: Vec<&Class> = Vec::new();
        let mut cur = c;
        while let Some(b) = cur.extends.as_deref().and_then(|b| self.class(b)) {
            if out.iter().any(|x| x.qname() == b.qname()) || b.qname() == c.qname() {
                break;
            }
            out.push(b);
            cur = b;
        }
        out
    }
}

/// Parses declaration files (see the module comment). Later files' classes of a name
/// already read are skipped (the first found wins, as on a class path).
pub fn parse<'a>(files: impl IntoIterator<Item = &'a str>, as3: bool) -> Api {
    let mut api = Api {
        as3,
        ..Default::default()
    };
    for text in files {
        let mut package = String::new();
        let mut class: Option<Class> = None;
        let mut doc = String::new();
        let mut header = true;
        for raw in text.lines() {
            let line = raw.trim();
            if let Some(c) = line.strip_prefix("//") {
                // The file's opening comment isn't a description.
                if !header {
                    doc = c.trim().to_owned();
                }
                continue;
            }
            header = false;
            if line.is_empty() || line == "{" {
                continue;
            }
            if line.starts_with('}') {
                if let Some(c) = class.take() {
                    if api.class(&c.qname()).is_none() {
                        api.classes.push(c);
                    }
                } else {
                    package.clear();
                }
                doc.clear();
                continue;
            }
            let words: Vec<&str> = line
                .trim_end_matches(['{', ';'])
                .split_whitespace()
                .filter(|w| !matches!(*w, "intrinsic" | "dynamic" | "public" | "final"))
                .collect();
            match words.first().copied() {
                Some("package") => {
                    package = words.get(1).copied().unwrap_or("").to_owned();
                    doc.clear();
                    continue;
                }
                Some(k @ ("class" | "interface")) => {
                    let full = words.get(1).copied().unwrap_or("");
                    let (pkg, name) = match full.rsplit_once('.') {
                        Some((p, n)) => (p.to_owned(), n.to_owned()),
                        None => (package.clone(), full.to_owned()),
                    };
                    let extends = words
                        .iter()
                        .position(|w| *w == "extends")
                        .and_then(|i| words.get(i + 1))
                        .map(|w| w.trim_end_matches(',').to_owned());
                    class = Some(Class {
                        name,
                        package: pkg,
                        extends,
                        interface: k == "interface",
                        doc: std::mem::take(&mut doc),
                        members: Vec::new(),
                    });
                    continue;
                }
                _ => {}
            }
            let Some(m) = member(line, class.as_ref().map(|c| c.name.as_str()), as3) else {
                doc.clear();
                continue;
            };
            let m = Member {
                doc: std::mem::take(&mut doc),
                ..m
            };
            match &mut class {
                Some(c) => {
                    if !c
                        .members
                        .iter()
                        .any(|x| x.name == m.name && x.kind == m.kind)
                    {
                        c.members.push(m);
                    }
                }
                None => {
                    if !api.globals.iter().any(|(_, x)| x.name == m.name) {
                        api.globals.push((package.clone(), m));
                    }
                }
            }
        }
    }
    api.classes.sort_by(|a, b| {
        (a.package.as_str(), a.name.to_lowercase())
            .cmp(&(b.package.as_str(), b.name.to_lowercase()))
    });
    api
}

/// One member line (`static function abs(x:Number):Number;`).
fn member(line: &str, class: Option<&str>, as3: bool) -> Option<Member> {
    let mut rest = line.trim_end_matches(';').trim();
    let mut is_static = false;
    loop {
        let w = rest.split_whitespace().next()?;
        match w {
            "intrinsic" | "public" | "private" | "override" | "native" | "final" => {}
            "static" => is_static = true,
            _ => break,
        }
        rest = rest[w.len()..].trim_start();
    }
    let (word, rest) = rest.split_once(char::is_whitespace)?;
    let rest = rest.trim();
    let typed = |s: &str| -> (String, String) {
        let s = s.split('=').next().unwrap_or(s).trim();
        match s.split_once(':') {
            Some((n, t)) => (n.trim().to_owned(), t.trim().to_owned()),
            None => (s.to_owned(), String::new()),
        }
    };
    match word {
        "var" | "const" | "event" => {
            let (name, ty) = typed(rest);
            let kind = match word {
                "event" => Kind::Event,
                "const" => Kind::Constant,
                // AS2 has no const; its all-caps statics are constants (Key.LEFT).
                _ if is_static && !as3 && name.chars().all(|c| !c.is_lowercase()) => Kind::Constant,
                _ => Kind::Property,
            };
            Some(Member {
                name,
                kind,
                is_static,
                params: String::new(),
                ty,
                doc: String::new(),
            })
        }
        "function" => {
            let (accessor, rest) = match rest.split_once(char::is_whitespace) {
                Some((a @ ("get" | "set"), r)) if r.trim_start().contains('(') => (Some(a), r),
                _ => (None, rest),
            };
            let open = rest.find('(')?;
            let close = rest.rfind(')')?;
            let name = rest[..open].trim().to_owned();
            let params = rest[open + 1..close].trim().to_owned();
            let ty = rest[close + 1..]
                .trim()
                .trim_start_matches(':')
                .trim()
                .to_owned();
            if let Some(a) = accessor {
                let ty = if a == "get" { ty } else { typed(&params).1 };
                return Some(Member {
                    name,
                    kind: Kind::Property,
                    is_static,
                    params: String::new(),
                    ty,
                    doc: String::new(),
                });
            }
            let kind = if Some(name.as_str()) == class {
                Kind::Constructor
            } else if !as3
                && class.is_some()
                && name.len() > 2
                && name.starts_with("on")
                && name[2..].starts_with(|c: char| c.is_uppercase())
            {
                Kind::Handler
            } else {
                Kind::Method
            };
            Some(Member {
                name,
                kind,
                is_static,
                params,
                ty: if ty == "Void" || ty == "void" {
                    if as3 { "void" } else { "Void" }.to_owned()
                } else {
                    ty
                },
                doc: String::new(),
            })
        }
        _ => None,
    }
}

/// SplashCraft's ActionScript 3.0 declarations (`actions/as3`).
/// (build.rs joins the folder's files into one text.)
const AS3_FILES: &[&str] = &[include_str!(concat!(env!("OUT_DIR"), "/as3_api.txt"))];

/// The API of ActionScript 3.0 (`as3`) or 1.0 and 2.0.
pub fn api(as3: bool) -> &'static Api {
    static APIS: [OnceLock<Api>; 2] = [OnceLock::new(), OnceLock::new()];
    APIS[usize::from(as3)].get_or_init(|| {
        if as3 {
            parse(AS3_FILES.iter().copied(), true)
        } else {
            let mut files: Vec<&'static str> = Vec::new();
            let mut seen: Vec<&'static str> = Vec::new();
            for folder in as2c::intrinsics::folders(10) {
                if std::ptr::eq(folder, as2c::intrinsics::STDMX) {
                    continue;
                }
                for (path, src) in folder.iter() {
                    if !seen.contains(path) {
                        seen.push(path);
                        files.push(src);
                    }
                }
            }
            parse(files, false)
        }
    })
}

/// A statement, operator or directive in the toolbox: name, what it inserts (`% … %` marks
/// the cursor's place), description.
pub type Entry = (&'static str, &'static str, &'static str);

/// The language's statements, by folder.
pub fn statements(as3: bool) -> Vec<(&'static str, Vec<Entry>)> {
    let mut v = vec![
        (
            "Conditions",
            vec![
                (
                    "if",
                    "if (% condition %) {\n}",
                    "Runs statements when a condition is true.",
                ),
                (
                    "else",
                    "else {\n}",
                    "Runs statements when the if before it was false.",
                ),
                (
                    "else if",
                    "else if (% condition %) {\n}",
                    "Tests another condition when the if before it was false.",
                ),
                (
                    "switch",
                    "switch (% expression %) {\n}",
                    "Runs the case that matches an expression.",
                ),
                ("case", "case % value %:", "One value of a switch."),
                (
                    "default",
                    "default:",
                    "A switch's statements for any other value.",
                ),
            ],
        ),
        (
            "Loops",
            vec![
                (
                    "for",
                    "for (% init; condition; next %) {\n}",
                    "Repeats while a condition is true, with a start and a step.",
                ),
                (
                    "for..in",
                    "for (% name in object %) {\n}",
                    "Repeats for each property name of an object.",
                ),
                (
                    "while",
                    "while (% condition %) {\n}",
                    "Repeats while a condition is true.",
                ),
                (
                    "do..while",
                    "do {\n} while (% condition %);",
                    "Runs once, then repeats while a condition is true.",
                ),
                ("break", "break;", "Leaves a loop or switch."),
                ("continue", "continue;", "Goes on with a loop's next round."),
            ],
        ),
        (
            "Exceptions",
            vec![
                (
                    "try..catch..finally",
                    "try {\n} catch (% error %) {\n} finally {\n}",
                    "Runs statements and handles the errors they throw.",
                ),
                ("throw", "throw % error %;", "Throws an error."),
            ],
        ),
        (
            "Functions and variables",
            vec![
                (
                    "function",
                    "function % name %() {\n}",
                    "Declares a function.",
                ),
                (
                    "return",
                    "return % value %;",
                    "Leaves a function, with a value.",
                ),
                ("var", "var % name %;", "Declares a variable."),
                (
                    "delete",
                    "delete % reference %;",
                    "Removes a property or variable.",
                ),
                (
                    "with",
                    "with (% object %) {\n}",
                    "Runs statements in an object's scope.",
                ),
            ],
        ),
        (
            "Classes",
            vec![
                (
                    "class",
                    "class % Name % {\n}",
                    "Declares a class (in its own .as file).",
                ),
                (
                    "interface",
                    "interface % Name % {\n}",
                    "Declares an interface (in its own .as file).",
                ),
                (
                    "extends",
                    "extends % Base %",
                    "The class a class builds on.",
                ),
                (
                    "implements",
                    "implements % Interface %",
                    "The interfaces a class has.",
                ),
                (
                    "import",
                    "import % package.Name %;",
                    "Lets a class be named without its package.",
                ),
                (
                    "static",
                    "static ",
                    "A member of the class itself, not its instances.",
                ),
                ("public", "public ", "A member any code can use."),
                ("private", "private ", "A member only the class can use."),
                (
                    "dynamic",
                    "dynamic ",
                    "A class whose instances take new properties.",
                ),
                (
                    "get",
                    "function get % name %() {\n}",
                    "A property's getter.",
                ),
                (
                    "set",
                    "function set % name %(value) {\n}",
                    "A property's setter.",
                ),
            ],
        ),
    ];
    if as3 {
        if let Some((_, c)) = v.iter_mut().find(|(n, _)| *n == "Classes") {
            c.extend([
                ("package", "package % name % {\n}", "A package's classes."),
                (
                    "protected",
                    "protected ",
                    "A member the class and its subclasses can use.",
                ),
                ("internal", "internal ", "A member its package can use."),
                ("override", "override ", "Replaces an inherited method."),
                (
                    "final",
                    "final ",
                    "A class or method that can't be extended or overridden.",
                ),
                ("const", "const % NAME %;", "Declares a constant."),
            ]);
        }
        if let Some((_, c)) = v.iter_mut().find(|(n, _)| *n == "Loops") {
            c.insert(
                2,
                (
                    "for each..in",
                    "for each (% value in object %) {\n}",
                    "Repeats for each value of an object, array or XML list.",
                ),
            );
        }
    }
    v
}

/// The operators, by folder.
pub fn operators(as3: bool) -> Vec<(&'static str, Vec<Entry>)> {
    let mut other = vec![
        ("new", "new % Class %()", "Makes an instance of a class."),
        (
            "typeof",
            "typeof % expression %",
            "The type of a value, as a string.",
        ),
        (
            "instanceof",
            "% object % instanceof % Class %",
            "Whether an object is of a class.",
        ),
        (
            "?:",
            "% condition % ? % a % : % b %",
            "One of two values, by a condition.",
        ),
        (".", ".", "A member of an object."),
        (
            "[]",
            "[% index %]",
            "An array element, or a property by name.",
        ),
        (
            "()",
            "(% expression %)",
            "Groups an expression, or calls a function.",
        ),
    ];
    if as3 {
        other.extend([
            (
                "is",
                "% value % is % Class %",
                "Whether a value is of a type.",
            ),
            (
                "as",
                "% value % as % Class %",
                "A value as a type, or null.",
            ),
            (
                "in",
                "% name % in % object %",
                "Whether an object has a property.",
            ),
        ]);
    }
    vec![
        (
            "Arithmetic",
            vec![
                ("+", " + ", "Adds numbers or joins strings."),
                ("-", " - ", "Subtracts."),
                ("*", " * ", "Multiplies."),
                ("/", " / ", "Divides."),
                ("++", "++", "Adds 1."),
                ("--", "--", "Subtracts 1."),
            ],
        ),
        (
            "Assignment",
            vec![
                ("=", " = ", "Assigns a value."),
                ("+=", " += ", "Adds and assigns."),
                ("-=", " -= ", "Subtracts and assigns."),
                ("*=", " *= ", "Multiplies and assigns."),
                ("/=", " /= ", "Divides and assigns."),
            ],
        ),
        (
            "Comparison",
            vec![
                ("==", " == ", "Equal."),
                ("!=", " != ", "Not equal."),
                ("===", " === ", "Equal and of the same type."),
                ("!==", " !== ", "Not strictly equal."),
                ("<", " < ", "Less than."),
                ("<=", " <= ", "Less than or equal."),
                (">", " > ", "Greater than."),
                (">=", " >= ", "Greater than or equal."),
            ],
        ),
        (
            "Logical",
            vec![
                ("&&", " && ", "Both true."),
                ("||", " || ", "Either true."),
                ("!", "!", "Not."),
            ],
        ),
        (
            "Bitwise",
            vec![
                ("&", " & ", "Bitwise and."),
                ("|", " | ", "Bitwise or."),
                ("^", " ^ ", "Bitwise exclusive or."),
                ("~", "~", "Bitwise not."),
                ("<<", " << ", "Shifts left."),
                (">>", " >> ", "Shifts right, keeping the sign."),
                (">>>", " >>> ", "Shifts right, filling with zeros."),
            ],
        ),
        ("Other", other),
    ]
}

/// The compiler directives.
pub fn directives(as3: bool) -> Vec<Entry> {
    if as3 {
        vec![(
            "include",
            "include \"% file.as %\"",
            "Includes an ActionScript file's text.",
        )]
    } else {
        vec![
            (
                "#include",
                "#include \"% file.as %\"",
                "Includes an ActionScript file's text.",
            ),
            (
                "#initclip",
                "#initclip",
                "Starts a symbol's initialization actions.",
            ),
            (
                "#endinitclip",
                "#endinitclip",
                "Ends a symbol's initialization actions.",
            ),
        ]
    }
}

/// The variable-name suffixes code hints know (`my_mc` is a MovieClip), ActionScript 2.0.
pub const AS2_SUFFIXES: &[(&str, &str)] = &[
    ("_mc", "MovieClip"),
    ("_array", "Array"),
    ("_str", "String"),
    ("_btn", "Button"),
    ("_txt", "TextField"),
    ("_fmt", "TextFormat"),
    ("_date", "Date"),
    ("_sound", "Sound"),
    ("_xml", "XML"),
    ("_xmlnode", "XMLNode"),
    ("_xmlsocket", "XMLSocket"),
    ("_color", "Color"),
    ("_cam", "Camera"),
    ("_mic", "Microphone"),
    ("_stream", "NetStream"),
    ("_nc", "NetConnection"),
    ("_so", "SharedObject"),
    ("_video", "Video"),
    ("_lv", "LoadVars"),
    ("_lc", "LocalConnection"),
    ("_cm", "ContextMenu"),
    ("_cmi", "ContextMenuItem"),
    ("_mcl", "MovieClipLoader"),
    ("_pj", "PrintJob"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_styles() {
        let as2 = parse(
            [
                "// header\nintrinsic dynamic class MovieClip\n{\n\tvar _x:Number;\n\t// Plays.\n\tfunction play():Void;\n\tfunction onEnterFrame():Void;\n}\n",
                "intrinsic class flash.geom.Point\n{\n\tfunction Point(x:Number, y:Number);\n\tstatic function distance(a:flash.geom.Point, b:flash.geom.Point):Number;\n}\nintrinsic function trace(value:Object):Void;\n",
            ],
            false,
        );
        let mc = as2.class("MovieClip").unwrap();
        assert_eq!(mc.members.len(), 3);
        assert_eq!(mc.members[1].doc, "Plays.");
        assert_eq!(mc.members[2].kind, Kind::Handler);
        let p = as2.class("flash.geom.Point").unwrap();
        assert_eq!(p.package, "flash.geom");
        assert_eq!(p.members[0].kind, Kind::Constructor);
        assert!(p.members[1].is_static);
        assert_eq!(p.members[1].param_names(), "a, b");
        assert_eq!(as2.globals[0].1.signature(), "trace(value:Object):Void");
        let as3 = parse(
            [
                "package flash.display {\nclass Sprite extends DisplayObjectContainer {\n\tvar buttonMode:Boolean;\n}\nclass MovieClip extends Sprite {\n\tfunction gotoAndPlay(frame:Object, scene:String = null):void;\n\tstatic const X:String;\n\tevent enterFrame:Event;\n}\nfunction f():void;\n}\n",
            ],
            true,
        );
        let mc = as3.class("MovieClip").unwrap();
        assert_eq!(mc.package, "flash.display");
        assert_eq!(as3.ancestors(mc)[0].name, "Sprite");
        assert_eq!(mc.members[0].param_names(), "frame, scene");
        assert_eq!(mc.members[1].kind, Kind::Constant);
        assert_eq!(mc.members[2].kind, Kind::Event);
        assert_eq!(as3.globals[0].0, "flash.display");
    }

    #[test]
    fn as2_api_from_as2c() {
        let a = api(false);
        let mc = a.class("MovieClip").unwrap();
        assert!(mc.members.iter().any(|m| m.name == "gotoAndPlay"));
        assert!(a.class("flash.filters.BlurFilter").is_some());
        assert!(a.globals.iter().any(|(_, m)| m.name == "trace"));
    }

    #[test]
    fn as3_api_files() {
        let a = api(true);
        assert!(a.classes.len() > 200, "{}", a.classes.len());
        let mc = a.class("flash.display.MovieClip").unwrap();
        let chain: Vec<String> = a.ancestors(mc).iter().map(|c| c.qname()).collect();
        assert_eq!(
            chain[..5],
            [
                "flash.display.Sprite",
                "flash.display.DisplayObjectContainer",
                "flash.display.InteractiveObject",
                "flash.display.DisplayObject",
                "flash.events.EventDispatcher"
            ]
        );
        let goto = mc.members.iter().find(|m| m.name == "gotoAndPlay").unwrap();
        assert_eq!(goto.param_names(), "frame, scene");
        assert!(
            a.globals
                .iter()
                .any(|(p, m)| p.is_empty() && m.name == "trace")
        );
        assert!(
            a.globals
                .iter()
                .any(|(p, m)| p == "flash.net" && m.name == "navigateToURL")
        );
        let sound = a.class("Sound").unwrap();
        assert!(
            sound
                .members
                .iter()
                .any(|m| m.name == "id3" && m.kind == Kind::Event)
        );
        assert!(
            sound
                .members
                .iter()
                .any(|m| m.name == "id3" && m.kind == Kind::Property)
        );
    }
}
