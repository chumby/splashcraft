//! Class loading and the class model: finding classes on the class path, their members and
//! types, and name resolution inside a class or script.

use crate::ast::*;
use crate::diag::{Code, Error, Pos, SourceMap};
use crate::parser::{self, Mode};
use crate::vfs::{self, SourceProvider};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberKind2 {
    Var,
    Method,
    /// A getter and/or setter.
    Property {
        get: bool,
        set: bool,
    },
}

#[derive(Clone, Debug)]
pub struct MemberInfo {
    pub is_static: bool,
    pub kind: MemberKind2,
    /// The member's type (full class name): a variable's or property's type, or a method's
    /// return type.
    pub ty: Option<String>,
}

#[derive(Debug)]
pub struct Class {
    /// Full dotted name.
    pub name: String,
    pub def: ClassDef,
    pub file: String,
    pub file_id: u32,
    pub scope: NameScope,
    pub superclass: Option<String>,
    pub interfaces: Vec<String>,
    pub members: HashMap<String, MemberInfo>,
    /// Loaded from the intrinsics (not compiled).
    pub intrinsic: bool,
}

/// What a name resolves against: the imports and package of a class file or script.
#[derive(Clone, Debug, Default)]
pub struct NameScope {
    pub package: String,
    pub imports: HashMap<String, String>,
    pub wildcards: Vec<String>,
    /// Imports of a class with the short name of another imported one: that one, it, where.
    pub clashes: Vec<(String, String, Pos)>,
}

impl NameScope {
    pub fn from_stmts(stmts: &[Stmt], package: &str) -> Self {
        let mut s = NameScope {
            package: package.to_string(),
            ..Default::default()
        };
        fn walk(st: &[Stmt], s: &mut NameScope) {
            for x in st {
                match &x.kind {
                    StmtKind::Import(n, at) => {
                        if let Some(p) = n.strip_suffix(".*") {
                            if !s.wildcards.iter().any(|w| w == p) {
                                s.wildcards.push(p.to_string());
                            }
                        } else {
                            let short = n.rsplit('.').next().unwrap_or(n).to_string();
                            match s.imports.get(&short) {
                                Some(first) if first != n => {
                                    s.clashes.push((first.clone(), n.clone(), *at));
                                }
                                _ => {
                                    s.imports.insert(short, n.clone());
                                }
                            }
                        }
                    }
                    StmtKind::InitClip(_, b) | StmtKind::On(_, b) | StmtKind::OnClipEvent(_, b) => {
                        walk(b, s)
                    }
                    _ => {}
                }
            }
        }
        walk(stmts, &mut s);
        s
    }
}

/// An embedded intrinsic source: path (relative to its folder) and text.
pub type Builtin = (&'static str, &'static str);

/// All classes loaded during one compilation.
pub struct Classes {
    pub map: HashMap<String, Class>,
    /// Names that were looked for and not found.
    pub missing: HashSet<String>,
    fs: Arc<dyn SourceProvider>,
    class_paths: Vec<String>,
    /// Embedded intrinsic folders, searched after the class path.
    builtins: Vec<&'static [Builtin]>,
    pub errors: Vec<Error>,
    /// Those of `missing` whose file is there but wrong (its error says so).
    pub broken: HashSet<String>,
    /// `parser::old_add` for the target version.
    pub old_add: bool,
    /// `Options::lite`.
    pub lite: bool,
    /// The target version.
    pub version: u8,
    pub load_order: Vec<String>,
    pub encoding: vfs::SourceEncoding,
}

impl std::fmt::Debug for Classes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Classes")
            .field("map", &self.map.keys())
            .field("missing", &self.missing)
            .field("class_paths", &self.class_paths)
            .field("errors", &self.errors)
            .field("broken", &self.broken)
            .finish_non_exhaustive()
    }
}

/// The class a short name is, in legacy 5.5's order: one of an `import a.*`, an imported one, one
/// without a package, and only then one of the package itself.
fn resolve_type(
    name: &str,
    scope: &NameScope,
    exists: &mut dyn FnMut(&str) -> bool,
) -> Option<String> {
    if name.contains('.') {
        return exists(name).then(|| name.to_string());
    }
    for w in &scope.wildcards {
        let f = format!("{w}.{name}");
        if exists(&f) {
            return Some(f);
        }
    }
    if let Some(f) = scope.imports.get(name) {
        return Some(f.clone());
    }
    if exists(name) {
        return Some(name.to_string());
    }
    let f = format!("{}.{name}", scope.package);
    (!scope.package.is_empty() && exists(&f)).then_some(f)
}

impl Classes {
    pub fn new(
        fs: Arc<dyn SourceProvider>,
        class_paths: Vec<String>,
        builtins: Vec<&'static [Builtin]>,
    ) -> Self {
        Classes {
            map: HashMap::new(),
            missing: HashSet::new(),
            fs,
            class_paths,
            builtins,
            errors: Vec::new(),
            broken: HashSet::new(),
            old_add: false,
            lite: false,
            version: 8,
            load_order: Vec::new(),
            encoding: Default::default(),
        }
    }

    fn find_source(&self, name: &str) -> Option<(String, Vec<u8>, bool)> {
        let rel = format!("{}.as", name.replace('.', "/"));
        for cp in &self.class_paths {
            let p = vfs::join(cp, &rel);
            if let Some(b) = self.fs.read(&p) {
                return Some((p, b, false));
            }
        }
        for b in &self.builtins {
            if let Some((p, t)) = b.iter().find(|(p, _)| *p == rel) {
                return Some((format!("<builtin>/{p}"), t.as_bytes().to_vec(), true));
            }
        }
        None
    }

    /// Whether a class exists (loading it if needed).
    pub fn exists(&mut self, sm: &mut SourceMap, name: &str) -> bool {
        self.load(sm, name).is_some()
    }

    /// Loads a class by full name. Returns its name when it exists.
    pub fn load(&mut self, sm: &mut SourceMap, name: &str) -> Option<String> {
        if self.map.contains_key(name) {
            return Some(name.to_string());
        }
        if self.missing.contains(name) || name.is_empty() {
            return None;
        }
        let Some((path, bytes, builtin)) = self.find_source(name) else {
            self.missing.insert(name.to_string());
            return None;
        };
        let text = if builtin {
            vfs::decode_source(&bytes)
        } else {
            vfs::decode_source_with(&bytes, self.encoding)
        };
        let fid = sm.add(path.clone(), text.clone());
        // `#include` in a class file: relative to the including file's folder.
        let fs = self.fs.clone();
        let enc = self.encoding;
        let mut dirs: Vec<(u32, String)> = vec![(fid, vfs::dirname(&path).to_string())];
        let mut loader = |name: &str, at: crate::diag::Pos| -> Result<(u32, String), Error> {
            let dir = dirs
                .iter()
                .find(|(f, _)| *f == at.file)
                .map(|(_, d)| d.clone())
                .unwrap_or_default();
            let p = vfs::join(&dir, &name.replace('\\', "/"));
            match fs.read(&p) {
                Some(b) => {
                    let t = if builtin {
                        vfs::decode_source(&b)
                    } else {
                        vfs::decode_source_with(&b, enc)
                    };
                    let id = sm.add(p.clone(), t.clone());
                    dirs.push((id, vfs::dirname(&p).to_string()));
                    Ok((id, t))
                }
                None => Err(Error::new(
                    crate::diag::Code::IncludeNotFound,
                    format!("Error opening include file {name}: File not found."),
                    at,
                )),
            }
        };
        let stmts = match parser::parse(
            &text,
            fid,
            Mode::ClassFile,
            false,
            self.old_add,
            Some(&mut loader),
        ) {
            Ok(s) => s,
            Err(e) => {
                self.errors.push(e);
                self.missing.insert(name.to_string());
                self.broken.insert(name.to_string());
                return None;
            }
        };
        let mut more = stmts.iter().filter_map(|s| match &s.kind {
            StmtKind::Class(c) => Some(c.pos),
            _ => None,
        });
        if !builtin && let Some(second) = more.nth(1) {
            self.errors.push(Error::new(
                Code::ClassDefinition,
                "Only one class or interface can be defined per ActionScript 2.0 .as file.",
                second,
            ));
            self.missing.insert(name.to_string());
            self.broken.insert(name.to_string());
            return None;
        }
        let mut def = None;
        for s in &stmts {
            if let StmtKind::Class(c) = &s.kind
                && (c.name == name || def.is_none())
            {
                def = Some((**c).clone());
            }
        }
        let Some(def) = def else {
            self.missing.insert(name.to_string());
            return None;
        };
        if def.name != name {
            // The file defines another class (found through a class path that points inside a
            // package): it is not the class looked for. One of another name altogether is legacy
            // 5.5's error.
            let short = |n: &str| n.rsplit('.').next().unwrap_or(n).to_string();
            if !builtin && short(&def.name) != short(name) {
                self.errors.push(Error::new(
                    Code::ClassDefinition,
                    format!(
                        "The class '{}' needs to be defined in a file whose relative path is '{}.as'.",
                        def.name,
                        def.name.replace('.', "/")
                    ),
                    def.pos,
                ));
                self.broken.insert(name.to_string());
            }
            self.missing.insert(name.to_string());
            return None;
        }
        let package = name
            .rsplit_once('.')
            .map(|(p, _)| p.to_string())
            .unwrap_or_default();
        let scope = NameScope::from_stmts(&stmts, &package);
        let intrinsic = builtin || def.is_intrinsic;
        let cls = Class {
            name: name.to_string(),
            def,
            file: path,
            file_id: fid,
            scope,
            superclass: None,
            interfaces: Vec::new(),
            members: HashMap::new(),
            intrinsic,
        };
        self.map.insert(name.to_string(), cls);
        self.load_order.push(name.to_string());
        self.resolve_signature(sm, name);
        Some(name.to_string())
    }

    /// Resolves a type name as written in the class or script with this scope.
    pub fn resolve(&mut self, sm: &mut SourceMap, name: &str, scope: &NameScope) -> Option<String> {
        let mut exists = |n: &str| self.load(sm, n).is_some();
        resolve_type(name, scope, &mut exists)
    }

    fn resolve_signature(&mut self, sm: &mut SourceMap, name: &str) {
        let (scope, ext, imps, members) = {
            let c = &self.map[name];
            (
                c.scope.clone(),
                c.def.extends.clone(),
                c.def.implements.clone(),
                c.def.members.clone(),
            )
        };
        let sup = ext.as_ref().and_then(|t| {
            let r = self.resolve(sm, &t.name, &scope);
            if r.is_none() {
                self.errors.push(Error::new(
                    Code::ClassNotFound,
                    format!("The class or interface '{}' could not be loaded.", t.name),
                    t.pos,
                ));
            }
            r
        });
        let ifs: Vec<String> = imps
            .iter()
            .filter_map(|t| self.resolve(sm, &t.name, &scope))
            .collect();
        let mut mem: HashMap<String, MemberInfo> = HashMap::new();
        let short = name.rsplit('.').next().unwrap_or(name).to_string();
        for m in &members {
            if let MemberKind::Method(f) = &m.kind
                && f.name.as_deref() == Some(short.as_str())
                && !m.mods.is_static
            {
                continue; // the constructor
            }
            let (n, kind, ty) = match &m.kind {
                MemberKind::Var(v) => (
                    v.name.clone(),
                    MemberKind2::Var,
                    v.ty.as_ref().map(|t| t.name.clone()),
                ),
                MemberKind::Method(f) => (
                    f.name.clone().unwrap_or_default(),
                    MemberKind2::Method,
                    f.ret.as_ref().map(|t| t.name.clone()),
                ),
                MemberKind::Getter(f) => (
                    f.name.clone().unwrap_or_default(),
                    MemberKind2::Property {
                        get: true,
                        set: false,
                    },
                    f.ret.as_ref().map(|t| t.name.clone()),
                ),
                MemberKind::Setter(f) => (
                    f.name.clone().unwrap_or_default(),
                    MemberKind2::Property {
                        get: false,
                        set: true,
                    },
                    f.params
                        .first()
                        .and_then(|p| p.ty.as_ref())
                        .map(|t| t.name.clone()),
                ),
            };
            // Types are resolved lazily (see `member_type`), to avoid loading every class a
            // signature mentions.
            match mem.get_mut(&n) {
                Some(e) => {
                    if let (
                        MemberKind2::Property { get: g1, set: s1 },
                        MemberKind2::Property { get, set },
                    ) = (&mut e.kind, kind)
                    {
                        *g1 |= get;
                        *s1 |= set;
                        if e.ty.is_none() {
                            e.ty = ty;
                        }
                    }
                }
                None => {
                    mem.insert(
                        n,
                        MemberInfo {
                            is_static: m.mods.is_static,
                            kind,
                            ty,
                        },
                    );
                }
            }
        }
        // Resolve member types now: the classes they name are part of the program.
        let tys: Vec<(String, String)> = mem
            .iter()
            .filter_map(|(k, m)| m.ty.clone().map(|t| (k.clone(), t)))
            .collect();
        {
            let c = self.map.get_mut(name).unwrap();
            c.superclass = sup.clone();
            c.interfaces = ifs.clone();
        }
        for (k, t) in tys {
            let r = if t == "Void" {
                None
            } else {
                self.resolve(sm, &t, &scope)
            };
            mem.get_mut(&k).unwrap().ty = r;
        }
        // What the built-in classes' methods take (a program's classes are looked through).
        if self.map[name].intrinsic {
            for m in &members {
                if let MemberKind::Method(f) | MemberKind::Setter(f) = &m.kind {
                    for t in f.params.iter().filter_map(|p| p.ty.as_ref()) {
                        if t.name != "Void" {
                            self.resolve(sm, &t.name, &scope);
                        }
                    }
                }
            }
        }
        let c = self.map.get_mut(name).unwrap();
        c.superclass = sup;
        c.interfaces = ifs;
        c.members = mem;
    }

    /// Finds a member in a class or its superclasses (an interface: those it extends): the
    /// class that declares it and the member.
    pub fn find_member(&self, class: &str, member: &str) -> Option<(&Class, &MemberInfo)> {
        let mut seen = HashSet::new();
        let mut open = vec![class];
        while let Some(i) = open.pop() {
            let Some(c) = self.map.get(i).filter(|c| c.def.is_interface) else {
                continue;
            };
            if let Some(m) = c.members.get(member) {
                return Some((c, m));
            }
            if seen.insert(i) {
                open.extend(c.interfaces.iter().rev().map(String::as_str));
            }
        }
        let mut cur = Some(class.to_string());
        let mut guard = 0;
        while let Some(c) = cur {
            let cls = self.map.get(&c)?;
            if let Some(m) = cls.members.get(member) {
                return Some((cls, m));
            }
            cur = cls.superclass.clone();
            if cur.is_none() && c != "Object" && cls.def.extends.is_none() {
                // Every class inherits from Object.
                cur = Some("Object".to_string());
            }
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        None
    }

    /// The resolved type of a member (loads the type's class).
    pub fn member_type(&mut self, sm: &mut SourceMap, class: &str, member: &str) -> Option<String> {
        let (owner, ty) = {
            let (c, m) = self.find_member(class, member)?;
            (c.name.clone(), m.ty.clone()?)
        };
        let scope = self.map[&owner].scope.clone();
        self.resolve(sm, &ty, &scope)
    }

    /// Whether a class's instances may have anything. A dynamic class's subclasses are dynamic too,
    /// but MovieClip's.
    pub fn is_dynamic(&self, class: &str) -> bool {
        let mut cur = Some(class.to_string());
        while let Some(c) = cur {
            let Some(cls) = self.map.get(&c) else {
                return true;
            };
            if cls.def.is_dynamic {
                return c != "MovieClip" || class == c;
            }
            cur = cls.superclass.clone();
        }
        false
    }

    /// Whether every superclass of a class was found (so its member list is complete).
    pub fn chain_complete(&self, class: &str) -> bool {
        let mut cur = Some(class.to_string());
        let mut guard = 0;
        while let Some(c) = cur {
            let Some(cls) = self.map.get(&c) else {
                return false;
            };
            if cls.def.extends.is_some() && cls.superclass.is_none() {
                return false;
            }
            cur = cls.superclass.clone();
            guard += 1;
            if guard > 64 {
                return false;
            }
        }
        true
    }

    pub fn is_subclass(&self, class: &str, of: &str) -> bool {
        let mut cur = Some(class.to_string());
        let mut guard = 0;
        while let Some(c) = cur {
            if c == of {
                return true;
            }
            let Some(cls) = self.map.get(&c) else {
                return false;
            };
            if cls
                .interfaces
                .iter()
                .any(|i| i == of || self.is_subclass(i, of))
            {
                return true;
            }
            cur = cls.superclass.clone();
            guard += 1;
            if guard > 64 {
                return false;
            }
        }
        false
    }

    pub fn get(&self, name: &str) -> Option<&Class> {
        self.map.get(name)
    }

    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    /// A position inside a class, for errors.
    pub fn pos_of(&self, name: &str) -> Pos {
        self.map.get(name).map(|c| c.def.pos).unwrap_or_default()
    }
}

/// Finds and loads the classes a piece of code refers to, in the order it refers to them.
#[derive(Debug)]
pub struct Discover<'c, 's> {
    pub classes: &'c mut Classes,
    pub sm: &'s mut SourceMap,
    pub scope: NameScope,
    pub found: Vec<String>,
    /// Names declared as locals somewhere in the code (they shadow classes).
    locals: Vec<HashSet<String>>,
    /// Explicitly imported classes, in import order.
    pub imported: Vec<String>,
}

impl<'c, 's> Discover<'c, 's> {
    pub fn new(classes: &'c mut Classes, sm: &'s mut SourceMap, scope: NameScope) -> Self {
        Discover {
            classes,
            sm,
            scope,
            found: Vec::new(),
            locals: Vec::new(),
            imported: Vec::new(),
        }
    }

    fn add(&mut self, full: String) {
        if !self.found.contains(&full) {
            self.found.push(full);
        }
    }

    pub fn type_ref(&mut self, t: &Option<TypeRef>) {
        if let Some(t) = t {
            if t.name == "Void" {
                return;
            }
            let scope = self.scope.clone();
            if let Some(f) = self.classes.resolve(self.sm, &t.name, &scope) {
                self.add(f);
            }
        }
    }

    fn is_local(&self, n: &str) -> bool {
        self.locals.iter().any(|s| s.contains(n))
    }

    fn name(&mut self, n: &str) {
        if self.is_local(n) || !n.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            return;
        }
        let scope = self.scope.clone();
        if let Some(f) = self.classes.resolve(self.sm, n, &scope) {
            self.add(f);
        }
    }

    /// The dotted name of a member chain made only of identifiers.
    fn dotted(e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Ident(n) => Some(n.clone()),
            ExprKind::Member(o, p) => Some(format!("{}.{}", Self::dotted(o)?, p)),
            _ => None,
        }
    }

    pub fn function(&mut self, f: &Function) {
        let mut decl: HashSet<String> = f.params.iter().map(|p| p.name.clone()).collect();
        if let Some(b) = &f.body {
            collect_decls(b, &mut decl);
        }
        for p in &f.params {
            self.type_ref(&p.ty);
        }
        self.type_ref(&f.ret);
        self.locals.push(decl);
        if let Some(b) = &f.body {
            self.stmts(b);
        }
        self.locals.pop();
    }

    pub fn class(&mut self, c: &ClassDef) {
        self.type_ref(&c.extends);
        for i in &c.implements {
            self.type_ref(&Some(i.clone()));
        }
        for m in &c.members {
            match &m.kind {
                MemberKind::Var(v) => {
                    self.type_ref(&v.ty);
                    if let Some(e) = &v.init {
                        self.expr(e);
                    }
                }
                MemberKind::Method(f) | MemberKind::Getter(f) | MemberKind::Setter(f) => {
                    self.function(f)
                }
            }
        }
    }

    /// A static variable's initialiser.
    pub fn static_init(&mut self, e: &Expr) {
        self.expr(e);
    }

    pub fn stmts(&mut self, s: &[Stmt]) {
        for x in s {
            self.stmt(x);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Expr(e) | StmtKind::Throw(e) => self.expr(e),
            StmtKind::Var(vs) => {
                for v in vs {
                    self.type_ref(&v.ty);
                    if let Some(e) = &v.init {
                        self.expr(e);
                    }
                }
            }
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
            StmtKind::While(c, b) | StmtKind::With(c, b) | StmtKind::TellTarget(c, b) => {
                self.expr(c);
                self.stmt(b);
            }
            StmtKind::DoWhile(b, c) => {
                self.stmt(b);
                self.expr(c);
            }
            StmtKind::For(i, c, u, b) => {
                match i {
                    Some(ForInit::Var(vs)) => {
                        for v in vs {
                            self.type_ref(&v.ty);
                            if let Some(e) = &v.init {
                                self.expr(e);
                            }
                        }
                    }
                    Some(ForInit::Expr(e)) => self.expr(e),
                    None => {}
                }
                if let Some(c) = c {
                    self.expr(c);
                }
                if let Some(u) = u {
                    self.expr(u);
                }
                self.stmt(b);
            }
            StmtKind::ForIn(v, o, b) => {
                match v {
                    ForInVar::Var(d) => self.type_ref(&d.ty),
                    ForInVar::Expr(e) => self.expr(e),
                }
                self.expr(o);
                self.stmt(b);
            }
            StmtKind::Return(Some(e)) => self.expr(e),
            StmtKind::Switch(v, cases) => {
                self.expr(v);
                for c in cases {
                    if let Some(t) = &c.test {
                        self.expr(t);
                    }
                    self.stmts(&c.body);
                }
            }
            StmtKind::Try(b, cs, f) => {
                self.stmts(b);
                for c in cs {
                    self.type_ref(&c.ty);
                    self.stmts(&c.body);
                }
                if let Some(f) = f {
                    self.stmts(f);
                }
            }
            StmtKind::IfFrameLoaded(a, b, c) => {
                if let Some(a) = a {
                    self.expr(a);
                }
                self.expr(b);
                self.stmt(c);
            }
            StmtKind::Function(f) => self.function(f),
            StmtKind::Import(n, _)
                if !n.ends_with(".*") && self.classes.load(self.sm, n).is_some() =>
            {
                self.imported.push(n.clone());
            }
            _ => {}
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Ident(n) => self.name(n),
            ExprKind::Member(o, _) => {
                if let Some(d) = Self::dotted(e) {
                    // The longest prefix that names a class, else walk the object.
                    let parts: Vec<&str> = d.split('.').collect();
                    if !self.is_local(parts[0]) {
                        for k in 2..=parts.len() {
                            let full = parts[..k].join(".");
                            if self.classes.load(self.sm, &full).is_some() {
                                self.add(full);
                                return;
                            }
                        }
                    }
                }
                self.expr(o);
            }
            ExprKind::Array(v) | ExprKind::Seq(v) => {
                for x in v {
                    self.expr(x);
                }
            }
            ExprKind::Object(v) => {
                for (_, x) in v {
                    self.expr(x);
                }
            }
            ExprKind::Function(f) => self.function(f),
            ExprKind::Index(o, i) => {
                self.expr(o);
                self.expr(i);
            }
            ExprKind::Call(c, a) | ExprKind::New(c, a) => {
                self.expr(c);
                for x in a {
                    self.expr(x);
                }
            }
            ExprKind::Unary(_, x) | ExprKind::Delete(x) => self.expr(x),
            ExprKind::Update { target, .. } => self.expr(target),
            ExprKind::Binary(_, a, b) | ExprKind::Logical(_, a, b) | ExprKind::Assign(_, a, b) => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Cond(a, b, c) => {
                self.expr(a);
                self.expr(b);
                self.expr(c);
            }
            _ => {}
        }
    }
}

/// Names a function body declares (`var`, `for (var ...)`, `function f`), not looking into
/// nested functions.
impl Discover<'_, '_> {
    /// The classes found, with the imported ones first in import order (legacy 5.5 loads a class
    /// when it meets its import). `all_imports` also keeps imports the code never uses.
    pub fn ordered(&self, all_imports: bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for i in &self.imported {
            if (all_imports || self.found.contains(i)) && !out.contains(i) {
                out.push(i.clone());
            }
        }
        for f in &self.found {
            if !out.contains(f) {
                out.push(f.clone());
            }
        }
        out
    }
}

pub fn collect_decls(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match &s.kind {
            StmtKind::Var(vs) => {
                for v in vs {
                    out.insert(v.name.clone());
                }
            }
            StmtKind::Function(f) => {
                if let Some(n) = &f.name {
                    out.insert(n.clone());
                }
            }
            StmtKind::Block(b) => collect_decls(b, out),
            StmtKind::If(_, t, e) => {
                collect_decls(std::slice::from_ref(t), out);
                if let Some(e) = e {
                    collect_decls(std::slice::from_ref(e), out);
                }
            }
            StmtKind::While(_, b)
            | StmtKind::DoWhile(b, _)
            | StmtKind::With(_, b)
            | StmtKind::TellTarget(_, b)
            | StmtKind::IfFrameLoaded(_, _, b) => collect_decls(std::slice::from_ref(b), out),
            StmtKind::For(i, _, _, b) => {
                if let Some(ForInit::Var(vs)) = i {
                    for v in vs {
                        out.insert(v.name.clone());
                    }
                }
                collect_decls(std::slice::from_ref(b), out);
            }
            StmtKind::ForIn(v, _, b) => {
                if let ForInVar::Var(d) = v {
                    out.insert(d.name.clone());
                }
                collect_decls(std::slice::from_ref(b), out);
            }
            StmtKind::Switch(_, cases) => {
                for c in cases {
                    collect_decls(&c.body, out);
                }
            }
            StmtKind::Try(b, cs, f) => {
                collect_decls(b, out);
                for c in cs {
                    out.insert(c.name.clone());
                    collect_decls(&c.body, out);
                }
                if let Some(f) = f {
                    collect_decls(f, out);
                }
            }
            _ => {}
        }
    }
}

impl Classes {
    /// Resolves a type name against the classes already loaded (no loading).
    pub fn resolve_loaded(&self, name: &str, scope: &NameScope) -> Option<String> {
        let mut exists = |n: &str| self.map.contains_key(n);
        resolve_type(name, scope, &mut exists)
    }

    /// The type of a member, resolved against the loaded classes.
    pub fn member_type_loaded(&self, class: &str, member: &str) -> Option<String> {
        let (_, m) = self.find_member(class, member)?;
        m.ty.clone()
    }
}
