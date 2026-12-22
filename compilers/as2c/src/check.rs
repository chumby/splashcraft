//! The mistakes legacy 5.5 finds in ActionScript 2.0 besides syntax: types, members that aren't
//! there, private and static ones, interfaces, returns, argument counts. Its rules are legacy
//! 5.5's, also where they look odd:
//!
//! * A class's code is strict: a name must be a variable, member, class or global. A script's
//!   (a frame's, a button's) isn't, but there variables' types are known wherever they are
//!   declared, and what is called is looked at; in a class's functions neither is so for the
//!   function's own variables.
//! * An expression whose type isn't known fits everywhere. So does what involves a class that
//!   isn't there, or that is only known by name (`stdmx`).

use crate::ast::*;
use crate::classes::{Class, Classes, MemberKind2, NameScope, collect_decls};
use crate::diag::{Code, Error, Pos};
use std::collections::{HashMap, HashSet};

const NOT_STATIC: &str = "The property being referenced does not have the static attribute.";
const PRIVATE: &str = "The member is private and cannot be accessed.";
const NO_FUNCTION: &str = "A function call on a non-function was attempted.";
const INTERFACE: &str = "The implementation of the interface method doesn't match its definition.";
const REPEATED: &str = "The same member name may not be repeated more than once.";

/// Global functions: the fewest and most arguments, where legacy 5.5 counts them, the type of what
/// they return, where it says one, and of their arguments.
type Global = (
    &'static str,
    Option<(usize, usize)>,
    Option<&'static str>,
    &'static [&'static str],
);
#[rustfmt::skip]
const GLOBALS: &[Global] = &[
    ("trace", Some((1, 1)), None, &[]),
    ("play", Some((0, 0)), None, &[]),
    ("stop", Some((0, 0)), None, &[]),
    ("gotoAndPlay", Some((1, 2)), None, &[]),
    ("gotoAndStop", Some((1, 2)), None, &[]),
    ("nextFrame", Some((0, 0)), None, &[]),
    ("prevFrame", Some((0, 0)), None, &[]),
    ("nextScene", Some((0, 0)), None, &[]),
    ("prevScene", Some((0, 0)), None, &[]),
    ("stopAllSounds", Some((0, 0)), None, &[]),
    ("toggleHighQuality", Some((0, 0)), None, &[]),
    ("stopDrag", Some((0, 0)), None, &[]),
    ("startDrag", Some((1, 6)), None, &[]),
    ("duplicateMovieClip", Some((3, 3)), None, &[]),
    ("removeMovieClip", Some((1, 1)), None, &[]),
    ("getURL", Some((1, 3)), None, &[]),
    ("loadMovie", Some((2, 3)), None, &[]),
    ("loadMovieNum", Some((2, 3)), None, &[]),
    ("loadVariables", Some((2, 3)), None, &[]),
    ("loadVariablesNum", Some((2, 3)), None, &[]),
    ("unloadMovie", Some((1, 1)), None, &[]),
    ("unloadMovieNum", Some((1, 1)), None, &[]),
    ("fscommand", Some((1, 2)), None, &[]),
    ("call", Some((1, 1)), None, &[]),
    ("print", Some((2, 2)), None, &[]),
    ("printAsBitmap", Some((2, 2)), None, &[]),
    ("printNum", Some((2, 2)), None, &[]),
    ("printAsBitmapNum", Some((2, 2)), None, &[]),
    ("getProperty", Some((2, 2)), None, &[]),
    ("setProperty", Some((3, 3)), None, &[]),
    ("set", None, None, &[]),
    ("eval", Some((1, 1)), None, &[]),
    ("targetPath", Some((1, 1)), Some("String"), &[]),
    ("getTimer", Some((0, 0)), Some("Number"), &[]),
    ("random", Some((1, 1)), Some("Number"), &[]),
    ("int", Some((1, 1)), Some("Number"), &[]),
    ("chr", Some((1, 1)), None, &[]),
    ("mbchr", Some((1, 1)), None, &[]),
    // (A number, but legacy 5.5 says so.)
    ("ord", Some((1, 1)), Some("String"), &[]),
    ("mbord", Some((1, 1)), None, &[]),
    ("length", Some((1, 1)), None, &[]),
    ("mblength", Some((1, 1)), None, &[]),
    ("substring", Some((2, 3)), None, &[]),
    ("mbsubstring", Some((2, 3)), None, &[]),
    ("parseInt", None, Some("Number"), &["String", "Number"]),
    ("parseFloat", None, Some("Number"), &["String"]),
    ("isNaN", None, Some("Boolean"), &[]),
    ("isFinite", None, Some("Boolean"), &[]),
    ("escape", None, Some("String"), &["String"]),
    ("unescape", None, Some("String"), &["String"]),
    ("getVersion", Some((0, 0)), Some("String"), &[]),
    ("setInterval", None, Some("Number"), &[]),
    ("setTimeout", None, Some("Number"), &[]),
    ("clearInterval", None, None, &["Number"]),
    ("clearTimeout", None, None, &["Number"]),
    ("updateAfterEvent", None, None, &[]),
    ("showRedrawRegions", None, None, &[]),
    ("ASnative", None, None, &[]),
    ("MMExecute", None, None, &["String"]),
    ("profile", None, None, &["Boolean"]),
    // (What they convert, not a class's instance: probe, Me59 to Me61 and Mg173.)
    ("Number", Some((1, 1)), Some("Number"), &[]),
    ("String", Some((1, 1)), Some("String"), &[]),
    ("Boolean", None, None, &[]),
    ("Array", None, None, &[]),
    ("Object", None, None, &[]),
    ("Date", None, None, &["Number"]),
    ("Function", None, None, &[]),
];

/// Global variables and properties by name, with their types.
fn global_type(n: &str) -> Option<Option<&'static str>> {
    Some(match n {
        "NaN" | "Infinity" | "_x" | "_y" | "_xscale" | "_yscale" | "_width" | "_height"
        | "_alpha" | "_rotation" | "_xmouse" | "_ymouse" | "_currentframe" | "_totalframes"
        | "_framesloaded" | "_highquality" | "_soundbuftime" => Some("Number"),
        "_name" | "_target" | "_url" | "_droptarget" | "_quality" | "newline" => Some("String"),
        "_visible" | "_focusrect" | "_focusRect" => Some("Boolean"),
        "_root" => Some("MovieClip"),
        "_global" | "_parent" => Some("Object"),
        "undefined" | "null" | "this" | "$version" | "_forceframerate" | "flash" => None,
        _ => {
            let level = n.strip_prefix("_level")?;
            (!level.is_empty() && level.bytes().all(|c| c.is_ascii_digit())).then_some(())?;
            Some("Object")
        }
    })
}

fn global(n: &str) -> Option<&'static Global> {
    GLOBALS.iter().find(|g| g.0 == n)
}

/// The function that is an action of its own which a call of `n` is, however it is capitalised:
/// `gotoandstop(3)`, the chumby control panel's `Int(v)`. It is that action even where a function,
/// variable, parameter or class member has the name, but for [`MOVIE_CLIP`]'s members in its
/// subclasses.
pub(crate) fn action(n: &str) -> Option<&'static str> {
    GLOBALS
        .iter()
        .find(|g| (g.1.is_some() || g.0 == "set") && g.0.eq_ignore_ascii_case(n))
        .map(|g| g.0)
}

/// The class whose members [`action`]s are in a subclass's instance methods: there
/// `gotoandstop(3)` is `this.gotoAndStop(3)`.
const MOVIE_CLIP: &str = "MovieClip";

/// Whether `name`, an [`action`], is the clip's own method in an instance method of `class`.
pub(crate) fn clip_method(classes: &Classes, class: &str, name: &str) -> bool {
    classes.is_subclass(class, MOVIE_CLIP)
        && classes.get(MOVIE_CLIP).is_some_and(|c| {
            (c.def.members.iter())
                .any(|m| matches!(m.kind, MemberKind::Method(_)) && parts(m).0 == name)
        })
}

/// The player's objects legacy 5.5 knows by name, and whether it looks at a parameter named as one
/// but for the case, where that is assigned to up to SWF 6.
const OBJECTS: &[(&str, bool)] = &[
    ("Array", true),
    ("Boolean", true),
    ("Button", true),
    ("Camera", false),
    ("Color", true),
    ("Date", true),
    ("Key", true),
    ("LoadVars", true),
    ("Math", true),
    ("Mouse", true),
    ("MovieClip", true),
    ("NetStream", false),
    ("Number", true),
    ("Object", true),
    ("Selection", true),
    ("SharedObject", false),
    ("Sound", true),
    ("Stage", true),
    ("String", true),
    ("System", false),
    ("TextField", true),
    ("XML", true),
];

/// The object `n` is, but for its case.
fn nearly(n: &str) -> Option<(&'static str, bool)> {
    (OBJECTS.iter().copied()).find(|(o, _)| *o != n && o.eq_ignore_ascii_case(n))
}

/// The global function a call of `n` calls.
fn called(n: &str) -> Option<&'static Global> {
    global(n).or_else(|| global(action(n)?))
}

/// What is known of an expression's value: its class, and whether it is the class itself.
#[derive(Clone, Debug, PartialEq)]
struct Ty {
    name: String,
    class: bool,
}

fn of(name: &str) -> Option<Ty> {
    Some(Ty {
        name: name.to_owned(),
        class: false,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Use {
    Read,
    Write,
    Call,
}

/// A variable of a function or script.
#[derive(Default)]
struct Local<'a> {
    ty: Option<String>,
    /// Its declaration was met (the first one counts).
    known: bool,
    function: Option<&'a Function>,
}

#[derive(Clone, Copy, PartialEq)]
enum Returns {
    Plain,
    Setter,
    Constructor,
}

struct Check<'a> {
    classes: &'a Classes,
    scope: &'a NameScope,
    class: Option<&'a Class>,
    scopes: Vec<HashMap<String, Local<'a>>>,
    /// Directly in a method (not in a function inside it): whether it is static.
    method: Option<bool>,
    with: usize,
    returns: (Option<String>, Returns),
    errors: Vec<Error>,
    as1: bool,
}

/// The mistakes in a class.
pub fn class(classes: &Classes, class: &Class) -> Vec<Error> {
    // Legacy 5.5's own come compiled: it never looks for mistakes in them (the same probe), and
    // there are some.
    if class.name.starts_with("mx.") {
        return Vec::new();
    }
    let mut c = Check::new(classes, &class.scope, Some(class));
    c.clashes();
    if !c.errors.is_empty() {
        return c.errors;
    }
    c.declaration(class);
    for m in &class.def.members {
        c.member(class, m);
    }
    c.errors
}

/// The mistakes in a script: in ActionScript 1.0 only those of the names legacy 5.5 knows.
pub fn script(classes: &Classes, scope: &NameScope, stmts: &[Stmt], as1: bool) -> Vec<Error> {
    let mut c = Check::new(classes, scope, None);
    c.as1 = as1;
    c.clashes();
    let mut top = HashMap::new();
    c.declared(stmts, &mut top);
    c.scopes.push(top);
    c.stmts(stmts);
    c.errors
}

fn short(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// One of `stdmx`'s: its members' names are there, not their types.
fn by_name_only(c: &Class) -> bool {
    c.file.starts_with("<builtin>/mx/")
}

/// A member's name and, if it is one, its function.
fn parts(m: &Member) -> (&str, Option<&Function>) {
    match &m.kind {
        MemberKind::Var(v) => (&v.name, None),
        MemberKind::Method(f) | MemberKind::Getter(f) | MemberKind::Setter(f) => {
            (f.name.as_deref().unwrap_or_default(), Some(f))
        }
    }
}

fn constructor(c: &Class) -> Option<(&Member, &Function)> {
    c.def.members.iter().find_map(|m| match &m.kind {
        MemberKind::Method(f) if f.name.as_deref() == Some(short(&c.name)) => Some((m, f)),
        _ => None,
    })
}

/// Whether a function's own code returns something or just returns.
fn has_return(s: &[Stmt]) -> bool {
    let one = |s: &Stmt| has_return(std::slice::from_ref(s));
    s.iter().any(|s| match &s.kind {
        StmtKind::Return(_) => true,
        StmtKind::Block(b) => has_return(b),
        StmtKind::If(_, t, e) => one(t) || e.as_ref().is_some_and(|e| one(e)),
        StmtKind::While(_, b)
        | StmtKind::DoWhile(b, _)
        | StmtKind::For(_, _, _, b)
        | StmtKind::ForIn(_, _, b)
        | StmtKind::With(_, b)
        | StmtKind::TellTarget(_, b)
        | StmtKind::IfFrameLoaded(_, _, b) => one(b),
        StmtKind::Switch(_, cases) => cases.iter().any(|c| has_return(&c.body)),
        StmtKind::Try(b, c, f) => {
            has_return(b)
                || c.iter().any(|c| has_return(&c.body))
                || f.as_ref().is_some_and(|f| has_return(f))
        }
        _ => false,
    })
}

impl<'a> Check<'a> {
    fn new(classes: &'a Classes, scope: &'a NameScope, class: Option<&'a Class>) -> Self {
        Check {
            classes,
            scope,
            class,
            scopes: Vec::new(),
            method: None,
            with: 0,
            returns: (None, Returns::Plain),
            errors: Vec::new(),
            as1: false,
        }
    }

    /// Two imported classes of the same short name.
    fn clashes(&mut self) {
        for (first, second, at) in &self.scope.clashes {
            self.error(
                Code::ClassDefinition,
                format!(
                    "The class '{second}' cannot be imported because its leaf name is already being resolved to imported class '{first}'."
                ),
                *at,
            );
        }
    }

    fn error(&mut self, code: Code, msg: impl Into<String>, pos: Pos) {
        if !self.as1 {
            self.errors.push(Error::new(code, msg, pos));
        }
    }

    // ---- classes ----

    /// A class's name, superclass, interfaces and members' declarations.
    fn declaration(&mut self, c: &'a Class) {
        let def = &c.def;
        if let Some(s) = c.superclass.as_deref() {
            if s == c.name {
                self.error(
                    Code::ClassDefinition,
                    "A class may not extend itself.",
                    def.pos,
                );
                return;
            }
            if !def.is_interface && self.classes.get(s).is_some_and(|s| s.def.is_interface) {
                self.error(
                    Code::ClassDefinition,
                    "A class may not extend an interface.",
                    def.pos,
                );
            }
        }
        if !def.is_interface {
            for i in &c.interfaces {
                let Some(i) = self.classes.get(i).filter(|i| self.whole(&i.name)) else {
                    continue;
                };
                if i.def.is_interface {
                    self.implements(c, i, 0);
                } else {
                    self.error(
                        Code::ClassDefinition,
                        "A class may not implement a class, only interfaces.",
                        def.pos,
                    );
                }
            }
        }
        for i in def.implements.iter() {
            self.there(i);
        }
        for m in &def.members {
            match &m.kind {
                MemberKind::Var(v) => v.ty.iter().for_each(|t| self.there(t)),
                MemberKind::Method(f) | MemberKind::Getter(f) | MemberKind::Setter(f) => {
                    f.ret.iter().for_each(|t| self.there(t));
                }
            }
        }
        // (kind, name): a getter and a setter go together.
        let mut seen: Vec<(u8, &str)> = Vec::new();
        for m in &def.members {
            let (name, f) = parts(m);
            if m.mods.is_public && m.mods.is_private {
                self.error(
                    Code::ClassDefinition,
                    "A member attribute was used incorrectly.",
                    m.pos,
                );
            }
            let kind = match &m.kind {
                MemberKind::Getter(_) => 1,
                MemberKind::Setter(_) => 2,
                _ => 0,
            };
            let makes = kind == 0 && f.is_some() && name == short(&c.name);
            let again = seen
                .iter()
                .any(|(k, n)| *n == name && (kind == 0 || *k == 0 || *k == kind));
            if again && makes {
                self.error(
                    Code::ClassDefinition,
                    "A class must have only one constructor.",
                    m.pos,
                );
            } else if again {
                self.error(Code::ClassDefinition, REPEATED, m.pos);
            }
            seen.push((kind, name));
            let Some(f) = f else { continue };
            if makes && m.mods.is_static {
                self.error(
                    Code::ClassDefinition,
                    "The only attributes allowed for constructor functions are public and private.",
                    m.pos,
                );
            }
            if makes && let Some(r) = &f.ret {
                self.error(
                    Code::ClassDefinition,
                    "A constructor may not specify a return type.",
                    r.pos,
                );
            }
            if kind == 1 && !f.params.is_empty() {
                self.error(
                    Code::ClassDefinition,
                    "A get function requires no parameters.",
                    m.pos,
                );
            }
            if kind == 2 && f.params.len() != 1 {
                self.error(
                    Code::ClassDefinition,
                    "A set function requires exactly one parameter.",
                    m.pos,
                );
            }
        }
    }

    /// A type that is named is there, or may be one of legacy 5.5's own `mx`.
    fn there(&mut self, t: &TypeRef) {
        if t.name == "Void"
            || t.name.starts_with("mx.")
            || self.classes.resolve_loaded(&t.name, self.scope).is_some()
            || (self.scope.wildcards.iter()).any(|w| w.starts_with("mx"))
        {
            return;
        }
        self.error(
            Code::ClassNotFound,
            format!("The class or interface '{}' could not be loaded.", t.name),
            t.pos,
        );
    }

    /// Whether class `c` has the methods of interface `i`, as they are there.
    fn implements(&mut self, c: &'a Class, i: &'a Class, depth: usize) {
        if depth > 32 {
            return;
        }
        for m in &i.def.members {
            let (name, Some(want)) = parts(m) else {
                continue;
            };
            let Some((owner, _)) = self.classes.find_member(&c.name, name) else {
                if self.whole(&c.name) {
                    self.error(
                        Code::ClassDefinition,
                        format!(
                            "The class must implement method '{name}' from interface '{}'.",
                            i.name
                        ),
                        c.def.pos,
                    );
                }
                continue;
            };
            if by_name_only(owner) {
                continue;
            }
            let Some(has) = owner.def.members.iter().find(|m| parts(m).0 == name) else {
                continue;
            };
            let named = |t: &Option<TypeRef>, s: &NameScope| {
                let t = &t.as_ref()?.name;
                Some((self.classes.resolve_loaded(t, s)).unwrap_or_else(|| t.clone()))
            };
            let same = match &has.kind {
                MemberKind::Var(_) => {
                    self.error(
                        Code::ClassDefinition,
                        "The implementation of an interface method must be a method, not a property.",
                        has.pos,
                    );
                    continue;
                }
                MemberKind::Method(f) => {
                    !has.mods.is_static
                        && !has.mods.is_private
                        && f.params.len() == want.params.len()
                        && named(&f.ret, &owner.scope) == named(&want.ret, &i.scope)
                        && f.params
                            .iter()
                            .zip(&want.params)
                            .all(|(a, b)| named(&a.ty, &owner.scope) == named(&b.ty, &i.scope))
                }
                _ => false,
            };
            if !same {
                self.error(Code::ClassDefinition, INTERFACE, has.pos);
            }
        }
        for up in &i.interfaces {
            if let Some(up) = self.classes.get(up)
                && up.def.is_interface
            {
                self.implements(c, up, depth + 1);
            }
        }
    }

    fn member(&mut self, c: &'a Class, m: &'a Member) {
        match &m.kind {
            MemberKind::Var(v) => {
                let Some(init) = &v.init else { return };
                self.scopes.push(HashMap::new());
                let before = self.errors.len();
                self.expr(init);
                if !m.mods.is_static && self.errors.len() == before && !self.constant(init) {
                    self.error(
                        Code::Semantic,
                        "A class's instance variables may only be initialized to compile-time constant expressions.",
                        init.pos,
                    );
                }
                if let Some(t) = self.declared_type(&v.ty) {
                    self.assigned(&t, init, v.pos);
                }
                self.scopes.pop();
            }
            MemberKind::Method(f) | MemberKind::Getter(f) | MemberKind::Setter(f) => {
                let returns = match &m.kind {
                    MemberKind::Setter(_) => Returns::Setter,
                    MemberKind::Method(_) if f.name.as_deref() == Some(short(&c.name)) => {
                        Returns::Constructor
                    }
                    _ => Returns::Plain,
                };
                self.method = Some(m.mods.is_static);
                self.function(f, returns, m.pos);
                self.method = None;
            }
        }
    }

    /// What a class's variables may start with.
    fn constant(&self, e: &Expr) -> bool {
        let all = |v: &[Expr]| v.iter().all(|x| self.constant(x));
        match &e.kind {
            ExprKind::Num(..)
            | ExprKind::Str(_)
            | ExprKind::Bool(_)
            | ExprKind::Null
            | ExprKind::Undefined
            | ExprKind::Function(_) => true,
            ExprKind::Array(v) | ExprKind::Seq(v) => all(v),
            ExprKind::Object(v) => v.iter().all(|(_, x)| self.constant(x)),
            ExprKind::Unary(_, x) => self.constant(x),
            ExprKind::Binary(_, a, b) | ExprKind::Logical(_, a, b) => {
                self.constant(a) && self.constant(b)
            }
            ExprKind::Cond(a, b, c) => self.constant(a) && self.constant(b) && self.constant(c),
            ExprKind::New(c, a) => {
                matches!(&c.kind, ExprKind::Ident(n) if ["Object", "Array", "Number", "String", "Boolean", "Function"].contains(&n.as_str()))
                    && all(a)
            }
            // The functions that are actions of their own.
            ExprKind::Call(c, a) => {
                matches!(&c.kind, ExprKind::Ident(n)
                    if n != "eval" && n != "Date" && self.own(n).is_none()
                        && called(n).is_some_and(|g| g.1.is_some() || ["Array", "Object", "Boolean"].contains(&g.0)))
                    && all(a)
            }
            ExprKind::Ident(n) => {
                self.own(n).is_some()
                    || self.itself(n)
                    || matches!(n.as_str(), "NaN" | "Infinity" | "newline" | "undefined")
            }
            ExprKind::Member(o, _) => {
                // (And what a class's member has, `DataSelector.prototype.getValue`, but not
                // further.)
                matches!(o.kind, ExprKind::Str(_) | ExprKind::Num(..))
                    || self.class_ref(o).is_some()
                    // (A class in full only if it is one of the player's: Mj08, Mg237.)
                    || (self.class_ref(e).and_then(|n| self.classes.get(&n)))
                        .is_some_and(|c| c.intrinsic)
                    || matches!(&o.kind, ExprKind::Member(c, _) if self.class_ref(c).is_some())
            }
            _ => false,
        }
    }

    /// Whether a variable may start with class `n`: only the class itself may, in a package and
    /// with a constructor (`var type:Object = Blinds;` in `mx.transitions.Blinds`).
    fn itself(&self, n: &str) -> bool {
        (self.class).is_some_and(|c| {
            c.name.contains('.') && short(&c.name) == n && constructor(c).is_some()
        })
    }

    // ---- names and types ----

    /// Whether all that is in a class is known.
    fn whole(&self, name: &str) -> bool {
        let mut cur = Some(name);
        for _ in 0..64 {
            let Some(n) = cur else { return true };
            let Some(c) = self.classes.get(n) else {
                return false;
            };
            if by_name_only(c) || c.def.extends.is_some() && c.superclass.is_none() {
                return false;
            }
            cur = c.superclass.as_deref();
        }
        false
    }

    fn local(&self, n: &str) -> Option<&Local<'a>> {
        self.scopes.iter().rev().find_map(|s| s.get(n))
    }

    /// In a function inside a class's: there its members are there, but not their types
    /// (probe, Me257).
    fn nested(&self) -> bool {
        self.class.is_some() && self.method.is_none() && self.scopes.len() > 1
    }

    /// The class's member an unqualified name is.
    fn own(&self, n: &str) -> Option<(&'a Class, &'a Member)> {
        self.class.and_then(|c| self.find(&c.name, n))
    }

    /// A class's or its superclasses' member, with the class that has it.
    fn find(&self, class: &str, name: &str) -> Option<(&'a Class, &'a Member)> {
        let (c, _) = self.classes.find_member(class, name)?;
        let m = c.def.members.iter().find(|m| parts(m).0 == name)?;
        Some((c, m))
    }

    fn class_named(&self, n: &str) -> Option<String> {
        if self.local(n).is_some() || self.own(n).is_some() {
            return None;
        }
        self.classes.resolve_loaded(n, self.scope)
    }

    fn dotted(e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Ident(n) => Some(n.clone()),
            ExprKind::Member(o, p) => Some(format!("{}.{p}", Self::dotted(o)?)),
            _ => None,
        }
    }

    /// The class an expression names.
    fn class_ref(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Ident(n) => self.class_named(n),
            ExprKind::Member(..) => {
                let d = Self::dotted(e)?;
                let first = d.split('.').next()?;
                if self.local(first).is_some() || self.own(first).is_some() {
                    return None;
                }
                self.classes.get(&d).map(|c| c.name.clone())
            }
            _ => None,
        }
    }

    fn declared_type(&self, t: &Option<TypeRef>) -> Option<String> {
        self.type_in(t, self.scope)
    }

    fn type_in(&self, t: &Option<TypeRef>, scope: &NameScope) -> Option<String> {
        let t = t.as_ref()?;
        if t.name == "Void" {
            return Some("Void".into());
        }
        self.classes.resolve_loaded(&t.name, scope)
    }

    /// The type a member has when it is read or written.
    fn member_type(&self, class: &str, name: &str, write: bool) -> Option<String> {
        if class == "FunctionArguments" {
            return match name {
                "length" => Some("Number".into()),
                "callee" | "caller" => Some("Function".into()),
                _ => None,
            };
        }
        let (owner, info) = self.classes.find_member(class, name)?;
        if by_name_only(owner) {
            return None;
        }
        match info.kind {
            MemberKind2::Method => Some("Function".into()),
            MemberKind2::Var => info.ty.clone(),
            MemberKind2::Property { .. } => {
                for m in owner.def.members.iter().filter(|m| parts(m).0 == name) {
                    match &m.kind {
                        MemberKind::Getter(f) if !write => {
                            return self.type_in(&f.ret, &owner.scope);
                        }
                        MemberKind::Setter(f) if write => {
                            return self.type_in(&f.params.first()?.ty, &owner.scope);
                        }
                        _ => {}
                    }
                }
                // Only the other one is there: legacy 5.5 takes it for a method.
                Some("Function".into())
            }
        }
    }

    /// The class of what a method returns.
    fn returned(&self, class: &str, name: &str) -> Option<Ty> {
        let (owner, m) = self.find(class, name)?;
        match &m.kind {
            _ if by_name_only(owner) => None,
            MemberKind::Method(f) => of(&self.type_in(&f.ret, &owner.scope)?),
            _ => None,
        }
    }

    /// The type of an assignment's target.
    fn target_type(&self, t: &Expr) -> Option<String> {
        match &t.kind {
            ExprKind::Member(o, p) => self.member_type(&self.type_of(o)?.name, p, true),
            ExprKind::Ident(n) if self.local(n).is_none() && self.own(n).is_some() => {
                if self.nested() {
                    return None;
                }
                self.member_type(&self.class?.name, n, true)
            }
            ExprKind::Ident(_) => self.type_of(t).filter(|t| !t.class).map(|t| t.name),
            _ => None,
        }
    }

    /// What is known of an expression's value.
    fn type_of(&self, e: &Expr) -> Option<Ty> {
        match &e.kind {
            ExprKind::Str(_) => of("String"),
            ExprKind::Num(..) | ExprKind::Update { .. } => of("Number"),
            ExprKind::Bool(_) | ExprKind::Delete(_) => of("Boolean"),
            ExprKind::Array(_) => of("Array"),
            ExprKind::Object(_) => of("Object"),
            ExprKind::Function(_) => of("Function"),
            ExprKind::This => (self.method == Some(false))
                .then(|| self.class.and_then(|c| of(&c.name)))
                .flatten(),
            ExprKind::Super => (self.method == Some(false))
                .then(|| of(self.class?.superclass.as_deref()?))
                .flatten(),
            ExprKind::Ident(n) => {
                if let Some(l) = self.local(n) {
                    if l.function.is_some() {
                        return of("Function");
                    }
                    return of(l.ty.as_deref()?);
                }
                if self.own(n).is_some() {
                    if self.nested() {
                        return None;
                    }
                    return of(&self.member_type(&self.class?.name, n, false)?);
                }
                if let Some(name) = self.class_named(n) {
                    return Some(Ty { name, class: true });
                }
                if n == "arguments" && self.class.is_some() {
                    return of("FunctionArguments");
                }
                of(global_type(n)??)
            }
            ExprKind::Member(o, p) => {
                if let Some(name) = self.class_ref(e) {
                    return Some(Ty { name, class: true });
                }
                of(&self.member_type(&self.type_of(o)?.name, p, false)?)
            }
            ExprKind::Call(c, _) => match &c.kind {
                ExprKind::Member(o, p) => match self.class_ref(c) {
                    Some(name) => of(&name),
                    None => self.returned(&self.type_of(o)?.name, p),
                },
                ExprKind::Ident(n) => {
                    if let Some(l) = self.local(n) {
                        return of(&self.declared_type(&l.function?.ret)?);
                    }
                    if self.own(n).is_some() {
                        if self.nested() {
                            return None;
                        }
                        return self.returned(&self.class?.name, n);
                    }
                    if let Some(g) = called(n) {
                        return of(g.2?);
                    }
                    of(&self.class_named(n)?)
                }
                _ => None,
            },
            ExprKind::New(c, _) => of(&self.class_ref(c)?),
            ExprKind::Unary(o, _) => of(match o {
                UnOp::Neg | UnOp::Plus | UnOp::BitNot => "Number",
                UnOp::Not => "Boolean",
                UnOp::TypeOf => "String",
                UnOp::Void => "Void",
            }),
            ExprKind::Binary(o, a, b) => match o {
                // Of two numbers too, nothing is said.
                BinOp::Add => {
                    let string = |e| self.type_of(e) == of("String");
                    if string(a) || string(b) {
                        of("String")
                    } else {
                        None
                    }
                }
                BinOp::StrAdd => of("String"),
                BinOp::Sub
                | BinOp::Mul
                | BinOp::Div
                | BinOp::Mod
                | BinOp::Shl
                | BinOp::Shr
                | BinOp::UShr
                | BinOp::BitAnd
                | BinOp::BitOr
                | BinOp::BitXor => of("Number"),
                _ => of("Boolean"),
            },
            ExprKind::Logical(_, a, b) | ExprKind::Cond(_, a, b) => self
                .type_of(a)
                .filter(|t| self.type_of(b).as_ref() == Some(t)),
            ExprKind::Assign(None, _, v) => self.type_of(v),
            ExprKind::Seq(v) => self.type_of(v.last()?),
            _ => None,
        }
    }

    /// Whether a value goes where `dst` is declared.
    fn fits(&self, src: &Ty, dst: &str) -> bool {
        if src.name == dst || dst == "Object" || src.class && dst == "Function" {
            return true;
        }
        if src.name == "FunctionArguments" {
            return dst == "Array";
        }
        (src.name != "Void" && !self.whole(&src.name))
            || !self.whole(dst)
            || self.classes.is_subclass(&src.name, dst)
    }

    /// `v` goes into a variable or property of type `dst`.
    fn assigned(&mut self, dst: &str, v: &Expr, pos: Pos) {
        if let Some(src) = self.type_of(v)
            && !self.fits(&src, dst)
        {
            self.error(
                Code::TypeMismatch,
                format!(
                    "Type mismatch in assignment statement: found {} where {dst} is required.",
                    src.name
                ),
                pos,
            );
        }
    }

    /// A call's arguments: how many there are doesn't matter.
    fn arguments(
        &mut self,
        f: &Function,
        scope: &NameScope,
        args: &[Expr],
        message: &str,
        pos: Pos,
    ) {
        for (p, a) in f.params.iter().zip(args) {
            if let (Some(dst), Some(src)) = (self.type_in(&p.ty, scope), self.type_of(a))
                && src.name != "Void"
                && !self.fits(&src, &dst)
            {
                self.error(Code::TypeMismatch, message, pos);
                return;
            }
        }
    }

    // ---- functions and statements ----

    /// What a script's statements declare, with types, for `script` and its functions.
    fn declared(&self, stmts: &'a [Stmt], out: &mut HashMap<String, Local<'a>>) {
        fn all<'a>(stmts: &'a [Stmt], f: &mut dyn FnMut(&'a Stmt)) {
            for s in stmts {
                f(s);
                let mut one = |s: &'a Stmt| all(std::slice::from_ref(s), f);
                match &s.kind {
                    StmtKind::Block(b) => all(b, f),
                    StmtKind::If(_, t, e) => {
                        one(t);
                        if let Some(e) = e {
                            one(e);
                        }
                    }
                    StmtKind::While(_, b)
                    | StmtKind::DoWhile(b, _)
                    | StmtKind::For(_, _, _, b)
                    | StmtKind::ForIn(_, _, b)
                    | StmtKind::With(_, b)
                    | StmtKind::TellTarget(_, b)
                    | StmtKind::IfFrameLoaded(_, _, b) => one(b),
                    StmtKind::Switch(_, cases) => cases.iter().for_each(|c| all(&c.body, f)),
                    StmtKind::Try(b, c, e) => {
                        all(b, f);
                        c.iter().for_each(|c| all(&c.body, f));
                        if let Some(e) = e {
                            all(e, f);
                        }
                    }
                    _ => {}
                }
            }
        }
        // The first declaration counts; a loop's variable that is also another one, and a
        // function that is there twice, are left alone.
        let mut loops = HashSet::new();
        let mut add = |name: &str, ty: Option<String>, function: Option<&'a Function>, l: bool| {
            let again = out.contains_key(name);
            let local = out.entry(name.to_owned()).or_insert_with(|| Local {
                ty,
                known: true,
                function,
            });
            let before = if l {
                !loops.insert(name.to_owned())
            } else {
                loops.contains(name)
            };
            if again && (l != before || function.is_some() || local.function.is_some()) {
                (local.ty, local.function) = (None, None);
            }
        };
        all(stmts, &mut |s| match &s.kind {
            StmtKind::Var(v) | StmtKind::For(Some(ForInit::Var(v)), ..) => {
                for v in v {
                    add(&v.name, self.declared_type(&v.ty), None, false);
                }
            }
            StmtKind::ForIn(ForInVar::Var(v), ..) => {
                add(&v.name, Some("String".into()), None, true);
            }
            StmtKind::Try(_, catches, _) => {
                for c in catches {
                    add(&c.name, self.declared_type(&c.ty), None, false);
                }
            }
            StmtKind::Function(f) => {
                if let Some(n) = &f.name {
                    add(n, None, Some(f), false);
                }
            }
            _ => {}
        });
    }

    fn function(&mut self, f: &'a Function, returns: Returns, pos: Pos) {
        let Some(body) = &f.body else { return };
        let mut scope = HashMap::new();
        for (i, p) in f.params.iter().enumerate() {
            if self.class.is_some() && f.params[..i].iter().any(|q| q.name == p.name) {
                self.error(
                    Code::ClassDefinition,
                    format!("Parameter {} cannot be declared multiple times", p.name),
                    p.pos,
                );
            }
            let ty = self.declared_type(&p.ty);
            scope.insert(
                p.name.clone(),
                Local {
                    ty,
                    known: true,
                    function: None,
                },
            );
        }
        if self.class.is_some() {
            let mut names = HashSet::new();
            collect_decls(body, &mut names);
            for n in names {
                scope.entry(n).or_default();
            }
        } else {
            self.declared(body, &mut scope);
        }
        self.scopes.push(scope);
        let ret = self.declared_type(&f.ret);
        if f.ret.is_some() && ret.as_deref() != Some("Void") && !has_return(body) {
            self.error(
                Code::Semantic,
                "A return statement is required in this function.",
                pos,
            );
        }
        let before = std::mem::replace(&mut self.returns, (ret, returns));
        self.stmts(body);
        self.returns = before;
        self.scopes.pop();
    }

    /// A function inside another's code or a script.
    fn inner(&mut self, f: &'a Function, pos: Pos) {
        let method = self.method.take();
        self.function(f, Returns::Plain, pos);
        self.method = method;
    }

    fn stmts(&mut self, s: &'a [Stmt]) {
        for s in s {
            self.stmt(s);
        }
    }

    fn var(&mut self, v: &'a VarDecl) {
        if v.init.is_some() {
            self.obscured(&v.name, Use::Write, v.pos);
        }
        if let Some(e) = &v.init {
            self.expr(e);
        }
        let ty = self.declared_type(&v.ty);
        if ty.as_deref() == Some("Void") {
            self.error(Code::Semantic, "A variable may not be of type Void.", v.pos);
            return;
        }
        if let (Some(t), Some(e)) = (&ty, &v.init) {
            self.assigned(t, e, v.pos);
        }
        self.meet(&v.name, ty);
    }

    /// A variable's declaration is met.
    fn meet(&mut self, name: &str, ty: Option<String>) {
        if let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(name))
            && !l.known
        {
            l.known = true;
            l.ty = ty;
        }
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Expr(e) | StmtKind::Throw(e) => self.expr(e),
            StmtKind::Var(v) => v.iter().for_each(|v| self.var(v)),
            StmtKind::Block(b)
            | StmtKind::On(_, b)
            | StmtKind::OnClipEvent(_, b)
            | StmtKind::InitClip(_, b) => self.stmts(b),
            StmtKind::If(c, t, e) => {
                self.expr(c);
                self.stmt(t);
                if let Some(e) = e {
                    self.stmt(e);
                }
            }
            StmtKind::While(c, b) | StmtKind::TellTarget(c, b) => {
                self.expr(c);
                self.stmt(b);
            }
            StmtKind::With(c, b) => {
                self.expr(c);
                self.with += 1;
                self.stmt(b);
                self.with -= 1;
            }
            StmtKind::DoWhile(b, c) => {
                self.stmt(b);
                self.expr(c);
            }
            StmtKind::For(i, c, u, b) => {
                match i {
                    Some(ForInit::Var(v)) => v.iter().for_each(|v| self.var(v)),
                    Some(ForInit::Expr(e)) => self.expr(e),
                    None => {}
                }
                for e in [c, u].into_iter().flatten() {
                    self.expr(e);
                }
                self.stmt(b);
            }
            StmtKind::ForIn(v, o, b) => {
                match v {
                    ForInVar::Var(v) => {
                        if v.ty.is_some()
                            && self.declared_type(&v.ty).is_some_and(|t| t != "String")
                        {
                            self.error(
                                Code::TypeMismatch,
                                "The only type allowed for a for-in loop iterator is String.",
                                v.pos,
                            );
                        }
                        self.meet(&v.name, None);
                    }
                    ForInVar::Expr(e) => self.expr(e),
                }
                self.expr(o);
                self.stmt(b);
            }
            StmtKind::Return(Some(e)) => {
                self.expr(e);
                let (ret, kind) = self.returns.clone();
                let not = match kind {
                    Returns::Setter => Some("A setter function may not return a value."),
                    Returns::Constructor => Some("A constructor may not return a value."),
                    Returns::Plain if ret.as_deref() == Some("Void") => {
                        Some("A function with return type Void may not return a value.")
                    }
                    Returns::Plain => None,
                };
                if let Some(m) = not {
                    self.error(Code::Semantic, m, e.pos);
                } else if let (Some(ret), Some(src)) = (ret, self.type_of(e))
                    && !self.fits(&src, &ret)
                {
                    self.error(
                        Code::TypeMismatch,
                        "The expression returned must match the function's return type.",
                        e.pos,
                    );
                }
            }
            StmtKind::Switch(v, cases) => {
                self.expr(v);
                for c in cases {
                    if let Some(t) = &c.test {
                        self.expr(t);
                    }
                    self.stmts(&c.body);
                }
            }
            StmtKind::Try(b, catches, f) => {
                self.stmts(b);
                for c in catches {
                    self.meet(&c.name, None);
                    self.stmts(&c.body);
                }
                if let Some(f) = f {
                    self.stmts(f);
                }
            }
            StmtKind::IfFrameLoaded(a, b, c) => {
                for e in a.iter().chain([b]) {
                    self.expr(e);
                }
                self.stmt(c);
            }
            StmtKind::Function(f) => self.inner(f, s.pos),
            _ => {}
        }
    }

    // ---- expressions ----

    /// A name that is read, written or called, in a class: it must be something.
    fn name(&mut self, n: &str, how: Use, pos: Pos) {
        let Some(class) = self.class else { return };
        if self.local(n).is_some() {
            return;
        }
        if let Some((owner, m)) = self.own(n) {
            // (Reading one is let pass: probe, Mg250.)
            if self.method == Some(true)
                && !m.mods.is_static
                && owner.name != "Object"
                && how != Use::Read
            {
                self.error(
                    Code::Semantic,
                    "Instance variables cannot be accessed in static functions.",
                    pos,
                );
            }
            return;
        }
        if self.with > 0
            || self.class_named(n).is_some()
            || global_type(n).is_some()
            || global(n).is_some()
            || how == Use::Call && called(n).is_some()
            || n == "arguments" && self.scopes.len() > 1
            || n == "arguments" && self.method.is_some()
            || self.classes.is_dynamic(&class.name)
            || !self.whole(&class.name)
        {
            return;
        }
        // A class that isn't there, or may be one of legacy 5.5's own `mx`, has its own error or
        // none.
        let root = format!("{n}.");
        if n == "mx"
            || self.scope.imports.contains_key(n)
            || (self.scope.wildcards.iter()).any(|w| w.starts_with("mx"))
            || (self.classes.map.keys()).any(|c| c.starts_with(&root))
            || self.classes.broken.contains(n)
            || (class.def.members.iter())
                .flat_map(|m| match &m.kind {
                    MemberKind::Var(v) => vec![&v.ty],
                    MemberKind::Method(f) | MemberKind::Getter(f) | MemberKind::Setter(f) => {
                        (f.params.iter().map(|p| &p.ty)).chain([&f.ret]).collect()
                    }
                })
                .flatten()
                .any(|t| t.name == n || t.name.starts_with(&root))
        {
            return;
        }
        self.missing(n, how, pos);
    }

    fn missing(&mut self, n: &str, how: Use, pos: Pos) {
        let what = if how == Use::Call {
            "method"
        } else {
            "property"
        };
        self.error(
            Code::NoSuchMember,
            format!("There is no {what} with the name '{n}'."),
            pos,
        );
    }

    /// A package's name with something that isn't in it: `flash.nope`.
    fn in_package(&mut self, e: &Expr) -> bool {
        let Some(d) = Self::dotted(e) else {
            return false;
        };
        let mut names = d.split('.');
        let first = names.next().unwrap_or_default();
        let Some(second) = names.next() else {
            return false;
        };
        if first != "flash" || self.local(first).is_some() {
            return false;
        }
        if self.own(first).is_some() || self.with > 0 {
            return false;
        }
        let known = ["display", "external", "filters", "geom", "net", "text"].contains(&second);
        if known {
            // Up to a class that is there.
            let mut at = d.match_indices('.').map(|(i, _)| &d[..i]);
            return !at.any(|c| self.classes.get(c).is_some()) && self.classes.get(&d).is_none();
        } else {
            self.error(
                Code::ClassNotFound,
                format!(
                    "There is no class or package with the name 'flash.{second}' found in package 'flash'."
                ),
                e.pos,
            );
        }
        true
    }

    /// `o.p`: whether it is there and may be used.
    fn access(&mut self, o: &Expr, p: &str, how: Use, pos: Pos) {
        let Some(t) = self.type_of(o) else { return };
        if ["Object", "FunctionArguments", "Void"].contains(&t.name.as_str()) && !t.class
            || ["prototype", "__proto__", "constructor"].contains(&p)
            || !self.whole(&t.name)
        {
            return;
        }
        let Some((owner, m)) = self.find(&t.name, p) else {
            if !self.classes.is_dynamic(&t.name) && !(t.class && self.find("Function", p).is_some())
            {
                self.missing(p, how, pos);
            }
            return;
        };
        let inside = (self.class).is_some_and(|c| self.classes.is_subclass(&c.name, &owner.name));
        if m.mods.is_private && !inside {
            self.error(Code::Semantic, PRIVATE, pos);
        } else if t.class && !m.mods.is_static && owner.name != "Object" {
            self.error(Code::Semantic, NOT_STATIC, pos);
        } else if matches!(o.kind, ExprKind::This) && m.mods.is_static {
            self.error(
                Code::Semantic,
                "Static members can only be accessed directly through classes.",
                pos,
            );
        }
    }

    /// The object of a member, up to the name it starts with.
    fn object(&mut self, e: &'a Expr, how: Use) {
        if self.class_ref(e).is_some() {
            return;
        }
        match &e.kind {
            ExprKind::Ident(n) => self.name(n, how, e.pos),
            ExprKind::Member(o, p) => {
                if self.in_package(e) {
                    return;
                }
                self.object(o, how);
                self.access(o, p, Use::Read, e.pos);
            }
            _ => self.expr(e),
        }
    }

    fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::This | ExprKind::Super if self.method == Some(true) => {
                let n = if matches!(e.kind, ExprKind::This) {
                    "this"
                } else {
                    "super"
                };
                self.error(
                    Code::Semantic,
                    format!("'{n}' is not accessible from this scope."),
                    e.pos,
                );
            }
            ExprKind::Ident(_) => self.object(e, Use::Read),
            ExprKind::Member(..) => self.object(e, Use::Read),
            ExprKind::Array(v) | ExprKind::Seq(v) => v.iter().for_each(|x| self.expr(x)),
            ExprKind::Object(v) => v.iter().for_each(|(_, x)| self.expr(x)),
            ExprKind::Function(f) => self.inner(f, e.pos),
            ExprKind::Index(o, i) => {
                self.expr(o);
                self.expr(i);
            }
            ExprKind::Call(c, a) => self.call(c, a, e),
            ExprKind::New(c, a) => {
                if let ExprKind::Ident(n) = &c.kind {
                    self.obscured(n, Use::Call, e.pos);
                }
                match self.class_ref(c).and_then(|n| self.classes.get(&n)) {
                    Some(class) => {
                        if let Some((m, f)) = constructor(class) {
                            let inside = (self.class)
                                .is_some_and(|c| self.classes.is_subclass(&c.name, &class.name));
                            if m.mods.is_private && !inside {
                                self.error(Code::Semantic, PRIVATE, e.pos);
                            }
                            self.arguments(f, &class.scope, a, "Type mismatch.", e.pos);
                        }
                    }
                    None => self.object(c, Use::Call),
                }
                a.iter().for_each(|x| self.expr(x));
            }
            ExprKind::Unary(_, x) | ExprKind::Delete(x) => self.expr(x),
            ExprKind::Update { target, .. } => self.expr(target),
            ExprKind::Binary(_, a, b) | ExprKind::Logical(_, a, b) => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Cond(a, b, c) => {
                self.expr(a);
                self.expr(b);
                self.expr(c);
            }
            ExprKind::Assign(o, t, v) => {
                match &t.kind {
                    ExprKind::Ident(n) => {
                        let local = self.scopes.len() > 1 && self.local(n).is_some();
                        if o.is_none() && (!local || nearly(n).is_some_and(|(_, looked)| looked)) {
                            self.obscured(n, Use::Write, t.pos);
                        }
                        self.name(n, Use::Write, t.pos);
                    }
                    ExprKind::Member(o, p) => {
                        if !self.in_package(t) {
                            self.object(o, Use::Write);
                            self.access(o, p, Use::Write, t.pos);
                        }
                    }
                    _ => self.expr(t),
                }
                self.expr(v);
                // `+=` too looks at what is added alone.
                if let Some(dst) = self.target_type(t) {
                    self.assigned(&dst, v, t.pos);
                }
            }
            _ => {}
        }
    }

    /// Says so if `n` is an object's name but for the case. From SWF 7 on, where names differ by
    /// case, only a call or `new` of one is wrong; in SWF 5 and 6 also giving it a value with `=`,
    /// though not just declaring it.
    fn obscured(&mut self, n: &str, how: Use, pos: Pos) {
        if self.class.is_some() {
            return;
        }
        let Some((object, _)) = nearly(n) else { return };
        if self.classes.version < 5 {
            return;
        }
        let m = if self.classes.version < 7 {
            format!("Case-insensitive identifier '{n}' will obscure built-in object '{object}'.")
        } else if how == Use::Call {
            format!(
                "The identifier '{n}' will not resolve to built-in object '{object}' at runtime."
            )
        } else {
            return;
        };
        self.named(m, pos);
    }

    /// A mistake ActionScript 1.0 has too.
    fn named(&mut self, message: String, pos: Pos) {
        let as1 = std::mem::take(&mut self.as1);
        self.error(Code::Semantic, message, pos);
        self.as1 = as1;
    }

    fn call(&mut self, c: &'a Expr, args: &'a [Expr], e: &Expr) {
        let pos = e.pos;
        args.iter().for_each(|x| self.expr(x));
        match &c.kind {
            ExprKind::Ident(n) if !c.paren && action(n).is_some() => {
                let name = action(n).unwrap_or_default();
                // (Its own `removeMovieClip()` it refuses, and those in another case.)
                let own = self.method != Some(true)
                    && (self.class).is_some_and(|c| clip_method(self.classes, &c.name, name));
                if own && n == name && name != "removeMovieClip" {
                    if let Some((owner, m)) = self.own(n)
                        && !self.nested()
                    {
                        self.called(owner, m, args, pos);
                    }
                    return;
                }
                self.counted(n, args, e);
            }
            ExprKind::Ident(n) => {
                self.obscured(n, Use::Call, pos);
                if let Some(l) = self.local(n) {
                    if self.class.is_some() {
                        return;
                    }
                    if let Some(f) = l.function {
                        self.arguments(f, self.scope, args, "Type mismatch.", pos);
                    } else if l.ty.as_ref().is_some_and(|t| t != "Function") {
                        self.error(Code::Semantic, NO_FUNCTION, pos);
                    }
                    return;
                }
                if n == "fscommand2" && self.own(n).is_none() {
                    if !self.classes.lite {
                        let m = "The currently targeted SWF Player does not support the FSCommand2 action.";
                        self.error(Code::Semantic, m, pos);
                    }
                    return;
                }
                self.name(n, Use::Call, c.pos);
                if let Some((owner, m)) = self.own(n) {
                    if !self.nested() {
                        self.called(owner, m, args, pos);
                    }
                    return;
                }
                self.counted(n, args, e);
            }
            ExprKind::Member(o, p) => {
                if self.class_ref(c).is_some() || self.in_package(c) {
                    return;
                }
                self.object(o, Use::Call);
                self.access(o, p, Use::Call, c.pos);
                if let Some(t) = self.type_of(o)
                    && (t.name != "Object" || t.class)
                    && let Some((owner, m)) = self.find(&t.name, p)
                {
                    self.called(owner, m, args, pos);
                }
            }
            ExprKind::Super => {
                self.expr(c);
                if let Some(up) = (self.class)
                    .and_then(|c| c.superclass.as_deref())
                    .and_then(|s| self.classes.get(s))
                    && let Some((_, f)) = constructor(up)
                {
                    let m = "This call to super does not match the superconstructor.";
                    self.arguments(f, &up.scope, args, m, pos);
                }
            }
            _ => self.expr(c),
        }
    }

    /// A global function is called: how many arguments, and of what types.
    fn counted(&mut self, n: &str, args: &[Expr], e: &Expr) {
        let pos = e.pos;
        let Some((_, count, _, types)) = called(n) else {
            return;
        };
        if let Some((least, most)) = count
            && !(*least..=*most).contains(&args.len())
        {
            let wants = if least == most {
                format!("exactly {least}")
            } else {
                format!("between {least} and {most}")
            };
            self.named(
                format!("Wrong number of parameters; {n} requires {wants}."),
                // (At its end.)
                Pos {
                    offset: e.end.saturating_sub(1).max(pos.offset),
                    ..pos
                },
            );
            return;
        }
        for (t, a) in types.iter().zip(args) {
            if self.type_of(a).is_some_and(|s| !self.fits(&s, t)) {
                self.error(Code::TypeMismatch, "Type mismatch.", pos);
                return;
            }
        }
    }

    /// A class's member is called.
    fn called(&mut self, owner: &'a Class, m: &'a Member, args: &[Expr], pos: Pos) {
        if by_name_only(owner) {
            return;
        }
        match &m.kind {
            MemberKind::Method(f) => self.arguments(f, &owner.scope, args, "Type mismatch.", pos),
            MemberKind::Var(v)
                if (self.type_in(&v.ty, &owner.scope)).is_some_and(|t| t != "Function") =>
            {
                self.error(Code::Semantic, NO_FUNCTION, pos);
            }
            _ => {}
        }
    }
}
