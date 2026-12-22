//! ABC (AVM2 bytecode) back to ActionScript 3.0 source: a class file for each class and
//! interface, a file for each package-level function, variable or namespace.
//!
//! Method bodies are read as the compiler writes them (its loops, `switch`, `try`, `with`,
//! short-circuit operators and conditional expressions); code it can't place becomes a comment
//! and a `throw` so that the file still compiles. Recompiling the output with as3c gives the
//! same bytecode for most methods: `as3c decompile-check` measures that.

mod ast;
mod body;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use as3c_abc::java::{decode_utf8, utf16_to_string};
use as3c_abc::model::{AbcFile, Multiname, Trait, TraitData, class_flag, kind, method_flag, trait_kind};

pub use ast::{Expr, Printer, Stmt};

/// A decompiled source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// The definition's qualified name (`a.b.Name`); a script with no public definition is
    /// `script<N>`.
    pub name: String,
    /// Where it goes on a source path: `a/b/Name.as`.
    pub path: String,
    pub text: String,
    /// Methods that weren't decompiled, and why.
    pub failures: Vec<String>,
    /// Its definition is `internal` (not a class path root).
    pub internal: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// The source files of an ABC block.
pub fn decompile(abc: &[u8]) -> Result<Vec<File>, Error> {
    let f = as3c_abc::read::read(abc).map_err(|e| Error(format!("not ABC: {e}")))?;
    Ok(decompile_abc(&f))
}

pub fn decompile_abc(abc: &AbcFile) -> Vec<File> {
    let cx = Ctx::new(abc);
    let mut out = Vec::new();
    for (si, script) in abc.scripts.iter().enumerate() {
        if let Some(f) = cx.script(si, script) {
            out.push(f);
        }
    }
    out
}

pub(crate) const AS3_NS: &str = "http://adobe.com/AS3/2006/builtin";

/// Namespaces known by URI, and where they are declared.
const KNOWN_NS: &[(&str, &str, &str)] = &[
    ("http://www.adobe.com/2006/actionscript/flash/proxy", "flash.utils", "flash_proxy"),
    ("http://www.adobe.com/2006/actionscript/flash/objectproxy", "mx.utils", "object_proxy"),
    ("http://www.adobe.com/2006/flex/mx/internal", "mx.core", "mx_internal"),
];

pub(crate) struct Ctx<'a> {
    pub abc: &'a AbcFile,
    /// Package of the file being written.
    pub pkg: RefCell<String>,
    pub imports: RefCell<BTreeSet<String>>,
    /// Namespaces code qualifies names with: opened with `use namespace`, so `ns::name` is
    /// bound when compiled, as it was.
    pub used_ns: RefCell<BTreeSet<String>>,
    /// Namespace URIs declared by a `namespace` definition in this ABC: (package, name).
    ns_defs: HashMap<String, (String, String)>,
    pub failures: RefCell<Vec<String>>,
    /// The function expressions being read, outermost first.
    pub open_functions: RefCell<Vec<u32>>,
    /// Simple names the file uses, and the package each stands for (another package's
    /// definition of the same name is written with its package).
    names: RefCell<HashMap<String, String>>,
    /// Names the file uses for definitions of two packages: always written with the package.
    ambiguous: RefCell<HashSet<String>>,
    /// The names the script itself defines.
    own: RefCell<HashSet<String>>,
    /// Names this ABC declares anywhere, and its definitions with their packages.
    declared: HashSet<String>,
    definitions: HashSet<(String, String)>,
    /// The initializer of the script being written.
    pub script_init: std::cell::Cell<u32>,
}

/// What a namespace means in source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    Public,
    Private,
    Protected,
    Internal,
    /// A user namespace: its name in source (`mx_internal`).
    Named(String),
    /// Package `public` of another package (a class or package-level definition).
    Package(String),
}

impl<'a> Ctx<'a> {
    fn new(abc: &'a AbcFile) -> Ctx<'a> {
        let mut cx = Ctx {
            abc,
            pkg: RefCell::new(String::new()),
            imports: RefCell::new(BTreeSet::new()),
            used_ns: RefCell::new(BTreeSet::new()),
            ns_defs: HashMap::new(),
            failures: RefCell::new(Vec::new()),
            open_functions: RefCell::new(Vec::new()),
            script_init: std::cell::Cell::new(u32::MAX),
            names: RefCell::new(HashMap::new()),
            ambiguous: RefCell::new(HashSet::new()),
            own: RefCell::new(HashSet::new()),
            declared: HashSet::new(),
            definitions: HashSet::new(),
        };
        let traits = (abc.instances.iter().map(|i| &i.traits))
            .chain(abc.classes.iter().map(|c| &c.traits))
            .chain(abc.scripts.iter().map(|s| &s.traits))
            .chain(abc.bodies.iter().map(|b| &b.traits));
        cx.declared = traits
            .flatten()
            .filter_map(|t| match abc.cpool.multiname(t.name) {
                Some(Multiname::QName { name, .. }) => Some(cx.string(*name)),
                _ => None,
            })
            .collect();
        cx.definitions = abc.scripts.iter().flat_map(|s| &s.traits).map(|t| cx.qname_parts(t.name)).collect();
        let mut defs = HashMap::new();
        for s in &abc.scripts {
            for t in &s.traits {
                if let TraitData::Slot { value_kind: kind::NAMESPACE | kind::PACKAGE_NS, value_index, .. } = t.data
                    && t.tag() == trait_kind::CONST
                    && let Some(uri) = cx.ns_uri(value_index)
                {
                    let (pkg, name) = cx.qname_parts(t.name);
                    defs.insert(uri, (pkg, name));
                }
            }
        }
        cx.ns_defs = defs;
        cx
    }

    pub fn string(&self, i: u32) -> String {
        match self.abc.cpool.string(i) {
            Some(b) => utf16_to_string(&decode_utf8(b)),
            None => String::new(),
        }
    }

    fn ns_uri(&self, i: u32) -> Option<String> {
        self.abc.cpool.namespace(i).map(|n| self.string(n.name))
    }

    pub fn access(&self, ns: u32) -> Access {
        let Some(n) = self.abc.cpool.namespace(ns) else { return Access::Public };
        let uri = self.string(n.name);
        match n.kind {
            kind::PACKAGE_NS => {
                let uri = self.package(n.name);
                if uri.is_empty() || uri == *self.pkg.borrow() { Access::Public } else { Access::Package(uri) }
            }
            kind::PRIVATE_NS => Access::Private,
            kind::PROTECTED_NS | kind::STATIC_PROTECTED_NS => Access::Protected,
            kind::PACKAGE_INTERNAL_NS => Access::Internal,
            _ => {
                if uri == AS3_NS {
                    return Access::Public;
                }
                match self.ns_name(&uri) {
                    Some(n) => {
                        // A namespace attribute needs it open too (`override ns function`).
                        self.used_ns.borrow_mut().insert(n.clone());
                        Access::Named(n)
                    }
                    None => Access::Public,
                }
            }
        }
    }

    /// A user namespace's name, imported where it is declared.
    pub fn ns_name(&self, uri: &str) -> Option<String> {
        if let Some((pkg, name)) = self.ns_defs.get(uri) {
            self.import(pkg, name);
            return Some(name.clone());
        }
        if let Some(&(_, pkg, name)) = KNOWN_NS.iter().find(|k| k.0 == uri) {
            self.import(pkg, name);
            return Some(name.to_string());
        }
        None
    }

    /// Imports a definition; the name it is written with.
    pub fn import(&self, pkg: &str, name: &str) -> String {
        if pkg == "__AS3__.vec" || pkg.contains(':') {
            return name.to_string();
        }
        if !pkg.is_empty() && pkg != *self.pkg.borrow() {
            self.imports.borrow_mut().insert(format!("{pkg}.{name}"));
        }
        if pkg.is_empty() {
            self.names.borrow_mut().entry(name.to_string()).or_default();
            return name.to_string();
        }
        // (`JSON` is also a class of newer players'; `a.x` is looked for in a package `a` first.)
        if self.ambiguous.borrow().contains(name)
            || name == "JSON" && !self.own.borrow().contains(name)
            || pkg.split('.').next() == Some(name) && !self.own.borrow().contains(name)
        {
            return format!("{pkg}.{name}");
        }
        let first = self.names.borrow_mut().entry(name.to_string()).or_insert_with(|| pkg.to_string()).clone();
        if first == pkg {
            return name.to_string();
        }
        if !self.own.borrow().contains(name) {
            self.ambiguous.borrow_mut().insert(name.to_string());
        }
        format!("{pkg}.{name}")
    }

    /// A name the compiler looked up in several packages: where this ABC defines it, else the
    /// packages are imported whole, as the source did.
    pub fn import_from_set(&self, ns_set: u32, name: &str) -> String {
        let pkgs: Vec<String> = (self.abc.cpool.ns_set(ns_set).unwrap_or_default().iter())
            .filter_map(|&n| self.abc.cpool.namespace(n))
            .filter(|n| n.kind == kind::PACKAGE_NS)
            .map(|n| self.package(n.name))
            .collect();
        if let Some(p) = pkgs.iter().find(|p| self.definitions.contains(&(p.to_string(), name.to_string()))) {
            return self.import(p, name);
        }
        for p in pkgs.iter().filter(|p| !p.is_empty() && **p != *self.pkg.borrow() && !p.contains(':')) {
            self.imports.borrow_mut().insert(format!("{p}.*"));
        }
        name.to_string()
    }

    /// A name as source can have it: one that isn't an identifier is changed the same way
    /// wherever this ABC's own declarations use it.
    pub fn name(&self, i: u32) -> String {
        let s = self.string(i);
        let mut legal = ast::legal_name(&s);
        if legal == s || !self.declared.contains(&s) {
            return s;
        }
        while self.declared.contains(&legal) {
            legal.push('_');
        }
        legal
    }

    /// A package's name, each part of it a legal one.
    fn package(&self, i: u32) -> String {
        let s = self.string(i);
        if s.is_empty() || s.contains(':') {
            return s;
        }
        s.split('.')
            .map(|p| if ast::is_ident(p) || p.chars().all(char::is_alphabetic) && !p.is_empty() { p.into() } else { ast::legal_name(p) })
            .collect::<Vec<_>>()
            .join(".")
    }

    /// A QName's (package, name); other names give their name and an empty package.
    pub fn qname_parts(&self, mn: u32) -> (String, String) {
        match self.abc.cpool.multiname(mn) {
            Some(Multiname::QName { ns, name, .. }) => {
                let n = self.abc.cpool.namespace(*ns);
                let pkg = match n {
                    Some(n) if n.kind == kind::PACKAGE_NS || n.kind == kind::PACKAGE_INTERNAL_NS => self.package(n.name),
                    // A package written as a plain namespace (the component compiler does).
                    Some(n) if n.kind == kind::NAMESPACE && self.definitions.contains(&(self.package(n.name), self.name(*name))) => {
                        self.package(n.name)
                    }
                    _ => String::new(),
                };
                (pkg, self.name(*name))
            }
            // A type the compiler names by its package alone (interfaces, some types).
            Some(Multiname::Multiname { name, ns_set, .. }) => {
                let set = self.abc.cpool.ns_set(*ns_set).unwrap_or_default();
                let pkg = match set {
                    [one] => self.abc.cpool.namespace(*one).filter(|n| n.kind == kind::PACKAGE_NS).map(|n| self.package(n.name)).unwrap_or_default(),
                    _ => String::new(),
                };
                (pkg, self.name(*name))
            }
            Some(Multiname::RTQName { name, .. }) => (String::new(), self.name(*name)),
            _ => (String::new(), String::new()),
        }
    }

    /// A type as written in a declaration (imported): `*` for none.
    pub fn type_name(&self, mn: u32) -> String {
        if mn == 0 {
            return "*".into();
        }
        match self.abc.cpool.multiname(mn) {
            Some(Multiname::TypeName { base, params }) => {
                let b = self.type_name(*base);
                let ps: Vec<String> = params.iter().map(|p| self.type_name(*p)).collect();
                format!("{b}.<{}>", ps.join(", "))
            }
            Some(_) => {
                let (pkg, name) = self.qname_parts(mn);
                if name.is_empty() {
                    return "*".into();
                }
                match self.abc.cpool.multiname(mn) {
                    Some(Multiname::Multiname { ns_set, .. }) if self.abc.cpool.ns_set(*ns_set).is_some_and(|s| s.len() > 1) => {
                        self.import_from_set(*ns_set, &name)
                    }
                    _ => self.import(&pkg, &name),
                }
            }
            None => "*".into(),
        }
    }

    /// A trait's name and what its namespace means.
    pub fn trait_name(&self, t: &Trait) -> (String, Access) {
        match self.abc.cpool.multiname(t.name) {
            Some(Multiname::QName { ns, name, .. }) => (self.name(*name), self.access(*ns)),
            _ => (self.qname_parts(t.name).1, Access::Public),
        }
    }

    /// A constant (slot value or parameter default) as source.
    pub fn value(&self, index: u32, vkind: u8) -> Option<Expr> {
        let cp = &self.abc.cpool;
        Some(match vkind {
            kind::INT => Expr::Int(*cp.ints.get(index.checked_sub(1)? as usize)? as i64),
            kind::UINT => Expr::Int(*cp.uints.get(index.checked_sub(1)? as usize)? as i64),
            kind::DOUBLE => Expr::Num(*cp.doubles.get(index.checked_sub(1)? as usize)?),
            kind::UTF8 => Expr::Str(self.string(index)),
            kind::TRUE => Expr::Bool(true),
            kind::FALSE => Expr::Bool(false),
            kind::NULL => Expr::Null,
            0 if index == 0 => return None,
            0 => Expr::Undefined,
            kind::NAMESPACE
            | kind::PACKAGE_NS
            | kind::PACKAGE_INTERNAL_NS
            | kind::PROTECTED_NS
            | kind::EXPLICIT_NS
            | kind::STATIC_PROTECTED_NS
            | kind::PRIVATE_NS => Expr::Str(self.ns_uri(index).unwrap_or_default()),
            _ => return None,
        })
    }

    fn metadata(&self, o: &mut String, indices: &[u32], ind: usize) {
        for &m in indices {
            let Some(md) = self.abc.metadata.get(m as usize) else { continue };
            let name = self.string(md.name);
            // Where the compiler found the definition, for its editor.
            if name.starts_with("__go_to_") {
                continue;
            }
            ast::indent(o, ind);
            // What was embedded is in the movie, not in a file any more.
            if name == "Embed" {
                o.push_str("// ");
            }
            let items: Vec<String> = md
                .items
                .iter()
                .map(|&(k, v)| {
                    let v = ast::string_lit(&self.string(v));
                    if k == 0 { v } else { format!("{}={v}", self.string(k)) }
                })
                .collect();
            if items.is_empty() {
                let _ = writeln!(o, "[{name}]");
            } else {
                let _ = writeln!(o, "[{name}({})]", items.join(", "));
            }
        }
    }

    // --------------------------------------------------------------------------------------
    // Files

    fn script(&self, si: usize, script: &as3c_abc::model::Script) -> Option<File> {
        self.ambiguous.borrow_mut().clear();
        *self.own.borrow_mut() = script.traits.iter().map(|t| self.qname_parts(t.name).1).collect();
        let file = self.script_text(si, script);
        if self.ambiguous.borrow().is_empty() {
            return file;
        }
        // Again, now that the names two packages have are known.
        self.script_text(si, script)
    }

    fn script_text(&self, si: usize, script: &as3c_abc::model::Script) -> Option<File> {
        // The public definition names the file; other definitions of the script (file-private
        // classes, helpers) go after its package block.
        let main = script
            .traits
            .iter()
            .find(|t| matches!(self.trait_ns_kind(t), Some(kind::PACKAGE_NS)))
            .or_else(|| script.traits.iter().find(|t| matches!(self.trait_ns_kind(t), Some(kind::PACKAGE_INTERNAL_NS))));
        let (pkg, name) = match main {
            Some(t) => {
                let (pkg, name) = self.qname_parts(t.name);
                // (They make a file's path.)
                let pkg = if pkg.contains([':', '/', '\\']) { ast::legal_name(&pkg) } else { pkg };
                (pkg, name)
            }
            None => (String::new(), format!("script{si}")),
        };
        let internal = main.is_none_or(|t| self.trait_ns_kind(t) != Some(kind::PACKAGE_NS));
        *self.pkg.borrow_mut() = pkg.clone();
        self.imports.borrow_mut().clear();
        *self.names.borrow_mut() = script.traits.iter().map(|t| self.qname_parts(t.name)).map(|(p, n)| (n, p)).collect();
        self.used_ns.borrow_mut().clear();
        self.failures.borrow_mut().clear();
        self.script_init.set(script.init);

        // The initializer's scope chain for each class (`getlex` of every base class) imports
        // nothing unless the script has code or values of its own.
        let before = (self.imports.borrow().clone(), self.names.borrow().clone());
        let init = self.script_init(script);
        if init.loose.is_empty() && init.values.is_empty() {
            (*self.imports.borrow_mut(), *self.names.borrow_mut()) = before;
        }
        let mut inside = String::new();
        let mut outside = String::new();
        let mut done_any = false;
        for t in &script.traits {
            let public = matches!(self.trait_ns_kind(t), Some(kind::PACKAGE_NS | kind::PACKAGE_INTERNAL_NS));
            let (o, ind) = if public { (&mut inside, 1) } else { (&mut outside, 0) };
            if !o.is_empty() {
                o.push('\n');
            }
            match &t.data {
                TraitData::Class { class, .. } => self.class(o, t, *class as usize, ind),
                TraitData::Method { method, .. } | TraitData::Function { method, .. } => {
                    let (n, acc) = self.trait_name(t);
                    self.metadata(o, &t.metadata, ind);
                    ast::indent(o, ind);
                    if ind > 0 {
                        o.push_str(&access_word(&acc, false));
                    }
                    self.method_decl(o, *method, &n, ind, t.tag(), false);
                }
                TraitData::Slot { .. } => self.slot(o, t, init.get(&self.trait_name(t).0), ind, false),
            }
            done_any = true;
        }
        if !init.loose.is_empty() {
            let _ = writeln!(outside, "\n// The script's own code:");
            Printer.stmts(&mut outside, &init.loose, 0);
            done_any = true;
        }
        if !done_any {
            return None;
        }
        let mut text = String::new();
        if pkg.is_empty() {
            text.push_str("package\n{\n");
        } else {
            let _ = writeln!(text, "package {pkg}\n{{");
        }
        let imports = self.imports.borrow().clone();
        let used_ns = self.used_ns.borrow().clone();
        for i in &imports {
            let _ = writeln!(text, "    import {i};");
        }
        for n in &used_ns {
            let _ = writeln!(text, "    use namespace {n};");
        }
        if !imports.is_empty() || !used_ns.is_empty() {
            text.push('\n');
        }
        text.push_str(&inside);
        text.push_str("}\n");
        if !outside.is_empty() {
            // File-private definitions see the package's imports only if they repeat them.
            text.push('\n');
            // and the package's own names only if they import them.
            if !pkg.is_empty() {
                let _ = writeln!(text, "import {pkg}.*;");
            }
            for i in &imports {
                let _ = writeln!(text, "import {i};");
            }
            for n in &used_ns {
                let _ = writeln!(text, "use namespace {n};");
            }
            if !pkg.is_empty() || !imports.is_empty() || !used_ns.is_empty() {
                text.push('\n');
            }
            text.push_str(&outside);
        }
        let qualified = if pkg.is_empty() { name.clone() } else { format!("{pkg}.{name}") };
        let path = if pkg.is_empty() { format!("{name}.as") } else { format!("{}/{name}.as", pkg.replace('.', "/")) };
        Some(File { name: qualified, path, text, failures: self.failures.borrow().clone(), internal })
    }

    fn is_script_level(&self, t: &Trait) -> bool {
        self.abc.scripts.iter().any(|s| s.traits.iter().any(|x| std::ptr::eq(x, t)))
    }

    fn trait_ns_kind(&self, t: &Trait) -> Option<u8> {
        match self.abc.cpool.multiname(t.name) {
            Some(Multiname::QName { ns, .. }) => self.abc.cpool.namespace(*ns).map(|n| n.kind),
            _ => None,
        }
    }

    /// The script initializer: values it gives package-level variables, and other code.
    fn script_init(&self, script: &as3c_abc::model::Script) -> Inits {
        let stmts = match body::method(self, script.init, body::Kind::ScriptInit) {
            Ok(f) => f.body,
            Err(e) => {
                self.failures.borrow_mut().push(format!("script initializer: {e}"));
                Vec::new()
            }
        };
        // Class definitions (`Name = Name`) are the classes themselves.
        let stmts: Vec<Stmt> = stmts
            .into_iter()
            .filter(|s| !matches!(s, Stmt::Expr(Expr::Assign(t, v)) if matches!((t.bare(), v.bare()), (Expr::Name(a), Expr::Name(b)) if a == b)))
            .collect();
        let names: Vec<String> =
            script.traits.iter().filter(|t| t.tag() == trait_kind::SLOT || t.tag() == trait_kind::CONST).map(|t| self.trait_name(t).0).collect();
        Inits::split(stmts, &names, &[])
    }

    // --------------------------------------------------------------------------------------
    // Classes

    fn class(&self, o: &mut String, t: &Trait, ci: usize, ind: usize) {
        let (Some(inst), Some(cls)) = (self.abc.instances.get(ci), self.abc.classes.get(ci)) else { return };
        let (name, acc) = self.trait_name(t);
        let interface = inst.flags & class_flag::INTERFACE != 0;
        self.metadata(o, &t.metadata, ind);
        ast::indent(o, ind);
        if ind > 0 {
            o.push_str(&access_word(&acc, false));
        }
        if inst.flags & class_flag::FINAL != 0 {
            o.push_str("final ");
        }
        if !interface && inst.flags & class_flag::SEALED == 0 {
            o.push_str("dynamic ");
        }
        o.push_str(if interface { "interface " } else { "class " });
        o.push_str(&name);
        let sup = self.type_name(inst.super_name);
        if !interface && sup != "Object" && sup != "*" {
            let _ = write!(o, " extends {sup}");
        }
        if !inst.interfaces.is_empty() {
            let v: Vec<String> = inst.interfaces.iter().map(|&i| self.type_name(i)).collect();
            let _ = write!(o, " {} {}", if interface { "extends" } else { "implements" }, v.join(", "));
        }
        o.push('\n');
        ast::indent(o, ind);
        o.push_str("{\n");
        let mut first = true;
        let mut gap = |o: &mut String| {
            if !first {
                o.push('\n');
            }
            first = false;
        };

        if interface {
            for t in &inst.traits {
                if let TraitData::Method { method, .. } = t.data {
                    gap(o);
                    let (n, _) = self.trait_name(t);
                    self.metadata(o, &t.metadata, ind + 1);
                    ast::indent(o, ind + 1);
                    self.method_decl(o, method, &n, ind + 1, t.tag(), true);
                }
            }
            ast::indent(o, ind);
            o.push_str("}\n");
            return;
        }

        // Statics: the class initializer's values for them, then any other code it has.
        let cinit = match body::method(self, cls.cinit, body::Kind::ClassInit) {
            Ok(f) => f.body,
            Err(e) => {
                self.failures.borrow_mut().push(format!("{name} static initializer: {e}"));
                Vec::new()
            }
        };
        let snames: Vec<String> = cls.traits.iter().map(|t| self.trait_name(t).0).collect();
        let statics = Inits::split(cinit, &snames, &[]);
        for t in &cls.traits {
            gap(o);
            self.member(o, t, &statics, ind + 1, true);
        }
        if !statics.loose.is_empty() {
            gap(o);
            Printer.stmts(o, &statics.loose, ind + 1);
        }

        // Instance variables, with the values the constructor gives them before `super()`.
        let ctor = body::method(self, inst.iinit, body::Kind::Constructor);
        let inames: Vec<String> = inst.traits.iter().map(|t| self.trait_name(t).0).collect();
        let (fields, ctor) = match ctor {
            Ok(mut f) => {
                let body = std::mem::take(&mut f.body);
                // A value made from the parameters stays in the constructor.
                let mut avoid: Vec<String> = f.params.iter().map(|p| p.name.clone()).collect();
                avoid.extend(f.rest.clone());
                avoid.push("arguments".into());
                let mut inits = Inits::split(body, &inames, &avoid);
                f.body = std::mem::take(&mut inits.loose);
                (inits, Ok(f))
            }
            Err(e) => (Inits::default(), Err(e)),
        };
        for t in inst.traits.iter().filter(|t| matches!(t.tag(), trait_kind::SLOT | trait_kind::CONST)) {
            gap(o);
            self.member(o, t, &fields, ind + 1, false);
        }
        gap(o);
        ast::indent(o, ind + 1);
        match ctor {
            Ok(mut f) => {
                // A `super()` with no arguments first is the one the compiler adds.
                if let Some(Stmt::Expr(Expr::Call(c, a))) = f.body.first()
                    && **c == Expr::SuperCtor
                    && a.is_empty()
                {
                    f.body.remove(0);
                }
                let _ = write!(o, "public function {name}({})", Printer.params(&f));
                o.push('\n');
                ast::indent(o, ind + 1);
                Printer.body(o, &f.body, ind + 1);
                o.push('\n');
            }
            Err(e) => {
                self.failures.borrow_mut().push(format!("{name} constructor: {e}"));
                let _ = writeln!(o, "public function {name}() {{ throw new Error({}); }}", ast::string_lit(&format!("not decompiled: {e}")));
            }
        }
        for t in inst.traits.iter().filter(|t| !matches!(t.tag(), trait_kind::SLOT | trait_kind::CONST)) {
            gap(o);
            self.member(o, t, &fields, ind + 1, false);
        }
        ast::indent(o, ind);
        o.push_str("}\n");
    }

    fn member(&self, o: &mut String, t: &Trait, inits: &Inits, ind: usize, is_static: bool) {
        match t.data {
            TraitData::Slot { .. } => self.slot(o, t, inits.get(&self.trait_name(t).0), ind, is_static),
            TraitData::Method { method, .. } | TraitData::Function { method, .. } => {
                let (n, acc) = self.trait_name(t);
                self.metadata(o, &t.metadata, ind);
                ast::indent(o, ind);
                if t.kind & trait_kind::FLAG_OVERRIDE != 0 {
                    o.push_str("override ");
                }
                if t.kind & trait_kind::FLAG_FINAL != 0 && !is_static {
                    o.push_str("final ");
                }
                o.push_str(&access_word(&acc, true));
                if is_static {
                    o.push_str("static ");
                }
                self.method_decl(o, method, &n, ind, t.tag(), false);
            }
            TraitData::Class { .. } => {}
        }
    }

    fn slot(&self, o: &mut String, t: &Trait, init: Option<&Expr>, ind: usize, is_static: bool) {
        let TraitData::Slot { type_name, value_index, value_kind, .. } = t.data else { return };
        let (n, acc) = self.trait_name(t);
        self.metadata(o, &t.metadata, ind);
        ast::indent(o, ind);
        if ind > 0 {
            o.push_str(&access_word(&acc, !self.is_script_level(t)));
        }
        if is_static {
            o.push_str("static ");
        }
        let ty = self.type_name(type_name);
        let is_ns = matches!(value_kind, kind::NAMESPACE | kind::PACKAGE_NS) && (ty == "Namespace" || ty == "*");
        if is_ns {
            let uri = self.ns_uri(value_index).unwrap_or_default();
            let _ = writeln!(o, "namespace {n} = {};", ast::string_lit(&uri));
            return;
        }
        o.push_str(if t.tag() == trait_kind::CONST { "const " } else { "var " });
        let _ = write!(o, "{n}:{ty}");
        let value = init.cloned().or_else(|| self.value(value_index, value_kind));
        if let Some(v) = value {
            let _ = write!(o, " = {}", Printer.expr(&v, ind));
        }
        o.push_str(";\n");
    }

    /// `function name(…):T { … }` (after its attributes).
    fn method_decl(&self, o: &mut String, m: u32, name: &str, ind: usize, tag: u8, interface: bool) {
        let kw = match tag {
            trait_kind::GETTER => "get ",
            trait_kind::SETTER => "set ",
            _ => "",
        };
        let native = self.abc.methods.get(m as usize).is_some_and(|mi| mi.flags & method_flag::NATIVE != 0);
        let kind = if interface || native { body::Kind::Signature } else { body::Kind::Method };
        match body::method(self, m, kind) {
            Ok(f) => {
                if native {
                    o.insert_str(o.rfind('\n').map_or(0, |i| i + 1) + ind * 4, "native ");
                }
                let _ = write!(o, "function {kw}{name}({}):{}", Printer.params(&f), f.ret);
                if interface || native {
                    o.push_str(";\n");
                } else {
                    o.push('\n');
                    ast::indent(o, ind);
                    Printer.body(o, &f.body, ind);
                    o.push('\n');
                }
            }
            Err(e) => {
                self.failures.borrow_mut().push(format!("{name}: {e}"));
                let sig = body::method(self, m, body::Kind::Signature).ok();
                let (params, ret) = sig.map(|f| (Printer.params(&f), f.ret)).unwrap_or_else(|| (String::new(), "*".into()));
                let _ = writeln!(o, "function {kw}{name}({params}):{ret}");
                ast::indent(o, ind);
                o.push_str("{\n");
                ast::indent(o, ind + 1);
                let _ = writeln!(o, "// Not decompiled: {e}");
                ast::indent(o, ind + 1);
                o.push_str("throw new Error(\"not decompiled\");\n");
                ast::indent(o, ind);
                o.push_str("}\n");
            }
        }
    }
}

fn access_word(a: &Access, member: bool) -> String {
    match a {
        Access::Public | Access::Package(_) => "public ".into(),
        Access::Private => "private ".into(),
        Access::Protected => "protected ".into(),
        Access::Internal => {
            if member {
                "internal ".into()
            } else {
                String::new()
            }
        }
        Access::Named(n) => format!("{n} "),
    }
}

/// Values an initializer gives variables (`name = value` statements first in it), and the
/// rest of its code.
#[derive(Default)]
struct Inits {
    values: Vec<(String, Expr)>,
    loose: Vec<Stmt>,
}

impl Inits {
    /// `ctor`: a constructor (initial values end at `super()`).
    fn split(stmts: Vec<Stmt>, names: &[String], avoid: &[String]) -> Inits {
        let mut out = Inits::default();
        let mut kept = Vec::new();
        let mut it = stmts.into_iter().peekable();
        while let Some(s) = it.peek() {
            if let Stmt::Var(_, _, None) = s {
                kept.extend(it.next());
                continue;
            }
            let Stmt::Expr(Expr::Assign(t, v)) = s else { break };
            let n = match t.bare() {
                Expr::Name(n) | Expr::Find(n) => n.clone(),
                Expr::Member(o, n) if **o == Expr::This => n.clone(),
                _ => break,
            };
            // `ns::name` for a member in a namespace of its own.
            let n = n.rsplit_once("::").map_or(n.clone(), |(_, b)| b.to_string());
            if !names.contains(&n) || out.values.iter().any(|(k, _)| *k == n) {
                break;
            }
            let text = Printer.expr(v.bare(), 0);
            if avoid.iter().any(|a| mentions(&text, a)) {
                break;
            }
            out.values.push((n, v.as_ref().clone().into_bare()));
            it.next();
        }
        kept.extend(it);
        out.loose = kept;
        out
    }

    fn get(&self, name: &str) -> Option<&Expr> {
        self.values.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }
}

/// Whether `name` appears in `text` as a word of its own.
fn mentions(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    text.match_indices(name).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + name.len()..].chars().next();
        !before.is_some_and(|c| word(c) || c == '.') && !after.is_some_and(word)
    })
}
