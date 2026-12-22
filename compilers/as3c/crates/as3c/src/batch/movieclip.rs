//! Legacy 5.5's timeline classes: a port of `adobe.asc.authoring.MovieClipMaker`, which legacy
//! 5.5's batch compiler runs on a
//! `make_movieclip` plug right after parsing it. It rewrites the tree: the timeline script becomes
//! a `public dynamic class … extends flash.display.MovieClip` (or goes into a provided document
//! class), each include of the plug (a frame script) becomes a method, definitions are hoisted out
//! of frame scripts into the class, and stage instances are declared.
//!
//! The IDE side of the contract (what legacy 5.5 puts into the plug) was reconstructed from legacy
//! 5.5 publishes: see the "Answers from Mac probes" section of the notes.
//!
//! Not ported yet: include `parameters` (ParameterInfo, seen with components only). Dialect 9
//! (the ECMAScript dialect) hoists frame functions as `public var f:Function` slots
//! (`hoistFunctionDefinition`).

use std::collections::HashSet;

use super::*;
use as3c_syntax::bridge::{Factory, with_factory_state};
use as3c_syntax::token::T;
use as3c_syntax::{FactoryState, Kind};

/// One `AuthIncludeInfo` of a timeline plug.
#[derive(Clone, Debug)]
pub struct TimelineInclude {
    /// `frame1`, …, or the class's short name for the constructor include.
    pub name: String,
    pub text: Vec<u8>,
    /// Frame scripts hoist their definitions into the class.
    pub hoisting: bool,
}

/// A `make_movieclip` plug: what legacy 5.5's IDE hands the compiler for a timeline class.
#[derive(Clone, Debug, Default)]
pub struct TimelinePlug {
    /// Dotted: `widget_fla.MainTimeline`, a linkage class, or the document class.
    pub classname: String,
    /// `flash.display.MovieClip`, or `""` for the default.
    pub base_classname: String,
    /// A user .as file supplies the class (`script` is its text, `filename` its path).
    pub class_provided: bool,
    /// The plug's file name: the origin of the main script (legacy 5.5: the FLA's folder with a
    /// trailing `/`), or the provided class's path.
    pub filename: String,
    /// The main script (empty for a timeline).
    pub script: Vec<u8>,
    pub includes: Vec<TimelineInclude>,
    /// Stage instances (`instanceNameNames` / `instanceNameTypes`).
    pub instances: Vec<(String, String)>,
    /// `initScriptString`.
    pub init_script: Option<String>,
}

/// MovieClipMaker's fields.
struct Mcm {
    f: FactoryState,
    fn_stack: Vec<bool>,
    fs_stack: Vec<bool>,
    hoisted: Vec<NodeId>,
    inside_package_def: bool,
    current_package_name: String,
    package_name: String,
    classname: String,
    base_classname: String,
    class_provided: bool,
    in_movieclip_class: bool,
    metadata_to_hoist: Vec<NodeId>,
    variable_names: HashSet<String>,
    /// One per parsed include: (program, context, final mark).
    units: Vec<Option<(NodeId, usize, i32)>>,
    /// The plug's path (`plug.pathspec`), where includes in its units resolve.
    path: String,
}

/// Include resolution relative to a folder (ASC: `ctx.path() + File.separator + filespec`).
struct DirIncludes<'c> {
    cp: &'c dyn ClassPath,
    dir: String,
}

impl as3c_syntax::IncludeResolver for DirIncludes<'_> {
    fn resolve(&self, _from: &str, filespec: &str) -> Result<(String, Vec<u8>), String> {
        self.cp.include(&format!("{}/_", self.dir.trim_end_matches('/')), filespec)
    }
}

impl Mcm {
    fn in_frame_script(&self) -> bool {
        self.fs_stack.last().copied().unwrap_or(false)
    }
    fn in_function_def(&self) -> bool {
        self.fn_stack.last().copied().unwrap_or(false)
    }
}

/// Legacy 5.5 FlexInfo.xml `<hoist-from-frame-script/>` metadata.
const HOIST_METADATA: [&str; 3] = ["Event", "Style", "SWF"];

impl Batch<'_> {
    fn fac<R>(&mut self, mc: &mut Mcm, mark: i32, f: impl FnOnce(&mut Factory) -> R) -> R {
        with_factory_state(&mut self.s.ast, &mut self.s.shared, &mut mc.f, mark, f)
    }

    /// Parse one unit MovieClipMaker parses itself (an include, `tempInit`, `implicitImports`)
    /// with a Context of its own, then ConfigurationEvaluator. Returns (program, context, mark).
    fn mc_parse_unit(&mut self, mc: &mut Mcm, origin: &str, qualified: Option<String>, bytes: &[u8]) -> Option<(NodeId, usize, i32)> {
        let first_include = self.s.ast.includes.len();
        let first_node = self.s.ast.nodes.len();
        // MovieClipMaker's Contexts get `setPath(plug.pathspec)`: includes resolve there.
        let includes = DirIncludes { cp: self.class_path, dir: mc.path.clone() };
        let popts = as3c_syntax::ParseOptions {
            as3_dialect: self.s.cx.dialect == 10,
            vectors: self.s.cx.es4_vectors,
            save_comments: false,
            config_code: self.opts.config_code.clone(),
            prior_errors: self.s.cx.err_count as usize,
            omit_trace: self.opts.omit_trace,
            include_resolver: Some(&includes),
            ..Default::default()
        };
        let ast = std::mem::take(&mut self.s.ast);
        let parsed = as3c_syntax::parse_into_state(ast, bytes, origin, &popts, &mut self.s.shared, &mut mc.f);
        self.s.ast = parsed.ast;
        for e in &parsed.errors {
            self.s.cx.diags.push(crate::sema::cx::Diag {
                origin: e.origin.clone(),
                line: e.line as i32,
                col: e.column as i32,
                code: e.code,
                message: e.message.clone(),
                warning: false,
                owner: self.s.cx.new_owner,
            });
            self.s.cx.err_count += 1;
        }
        let program = parsed.program?;
        let ctx = self.s.cx.new_context(origin, Some(InputBuffer::new(parsed.text.clone())));
        self.s.cx.ctxs[ctx].qualified_origin = qualified;
        for i in first_node..self.s.ast.nodes.len() {
            let n = NodeId(i as u32);
            if matches!(
                self.s.ast.kind(n),
                Kind::FunctionCommon(_)
                    | Kind::ClassDefinition { .. }
                    | Kind::FunctionDefinition { .. }
                    | Kind::PackageDefinition { .. }
                    | Kind::ImportDirective { .. }
                    | Kind::Program { .. }
            ) {
                self.s.nodes.d(n).cx = Some(ctx);
            }
        }
        crate::sema::compile::assign_include_contexts_from(&mut self.s, first_include);
        self.s.nodes.d(program).cx = Some(ctx);
        let saved = self.s.cx.cur;
        self.s.cx.cur = ctx;
        let mut ce = ConfigurationEvaluator::new();
        ce.eval(&mut self.s, program);
        self.s.cx.cur = saved;
        Some((program, ctx, parsed.final_mark))
    }

    /// `MovieClipMaker.evaluate(ProgramNode)` for plug `p`, whose main script was parsed with
    /// the factory state `f`.
    pub(super) fn movie_clip_maker(&mut self, p: usize, program: NodeId, f: FactoryState) {
        let PlugSource::Timeline(t) = &self.plugs[p].source else { return };
        let t = t.clone();
        let (package_name, classname) = match t.classname.rfind('.') {
            Some(i) => (t.classname[..i].to_string(), t.classname[i + 1..].to_string()),
            None => (String::new(), t.classname.clone()),
        };
        let mut mc = Mcm {
            f,
            fn_stack: vec![false],
            fs_stack: vec![false],
            hoisted: Vec::new(),
            inside_package_def: false,
            current_package_name: String::new(),
            package_name,
            classname,
            base_classname: t.base_classname.clone(),
            class_provided: t.class_provided,
            in_movieclip_class: false,
            metadata_to_hoist: Vec::new(),
            variable_names: HashSet::new(),
            units: Vec::new(),
            path: if t.class_provided {
                t.filename.rfind('/').map(|i| t.filename[..i].to_string()).unwrap_or_default()
            } else {
                t.filename.trim_end_matches('/').to_string()
            },
        };
        let Kind::Program { statements, .. } = *self.s.ast.kind(program) else { return };
        if mc.class_provided {
            let items = self.s.ast.list_items(statements).to_vec();
            if items.is_empty() {
                return;
            }
            match items.iter().copied().find(|&s| matches!(self.s.ast.kind(s), Kind::PackageDefinition { .. })) {
                Some(pkg) => self.mc_walk(&mut mc, &t, pkg),
                None => self.mc_walk(&mut mc, &t, statements),
            }
            return;
        }

        // ---- generated class ----
        mc.in_movieclip_class = true;
        let pname = mc.package_name.clone();
        let pkgdef = self.fac(&mut mc, 0, |f| {
            let pin = if pname.is_empty() {
                let e = f.identifier("", 0);
                f.package_identifiers(None, e, false)
            } else {
                let mut pin = None;
                for part in pname.split('.') {
                    let id = f.identifier(part, 0);
                    pin = Some(f.package_identifiers(pin, id, false));
                }
                pin.unwrap()
            };
            let pn = f.package_name(pin);
            f.start_package(Some(pn))
        });
        let Ok(pkgdef) = pkgdef else {
            self.s.cx.abort = true;
            return;
        };
        let implicit = match self.opts.implicit_imports.clone() {
            Some(bytes) => self.mc_parse_unit(&mut mc, "implicitImports", None, &bytes),
            None => None,
        };
        self.handle_frame_scripts(&mut mc, &t, statements, None);
        let cls_name = if mc.classname.is_empty() { "TopClass".to_string() } else { mc.classname.clone() };
        let mut base = "flash.display.MovieClip".to_string();
        let mut qualified = true;
        if !mc.base_classname.is_empty() {
            base = mc.base_classname.clone();
            qualified = false;
        }
        let meta = mc.metadata_to_hoist.clone();
        let cls = self.fac(&mut mc, 0, |f| {
            let ident = f.identifier(&cls_name, 0);
            let mut qual = None;
            if let Some(dot) = base.rfind('.')
                && dot < base.len() - 1
            {
                let pkg_of_base = base[..dot].to_string();
                base = base[dot + 1..].to_string();
                let _unused = f.identifier(&pkg_of_base, 0);
                qual = Some(f.literal_string(&pkg_of_base, 0));
                qualified = true;
            }
            let base_id = f.identifier(&base, 0);
            let base_qid = f.qualified_identifier(qual, &base, 0);
            let get = if qualified { f.get_expression(base_qid) } else { f.get_expression(base_id) };
            let base_expr = f.member_expression(None, get);
            let public = f.identifier("public", 0);
            let attrs = f.attribute_list(public, None);
            let dyn_id = f.identifier("dynamic", 0);
            let dyn_get = f.get_expression(dyn_id);
            let dyn_expr = f.member_expression(None, dyn_get);
            let dyn_list = f.list(None, Some(dyn_expr));
            let attrs = f.attribute_list(dyn_list, Some(attrs));
            f.start_class_defs();
            let cls = f.class_definition(Some(attrs), ident, Some(base_expr), Some(statements));
            for &md in &meta {
                f.ast().metadata.entry(cls).or_default().push(md);
                if let Kind::MetaData { def, .. } = f.ast().kind_mut(md) {
                    *def = Some(cls);
                }
            }
            let sl = f.statement_list(None, Some(cls));
            f.finish_package(Some(sl));
            cls
        });
        let _ = cls;
        let Kind::PackageDefinition { statements: Some(pkg_statements), .. } = *self.s.ast.kind(pkgdef) else { return };
        let pkg_defs = mc.f.pkg_defs.clone();
        let has_unnamed = mc.f.has_unnamed_package;
        if let Kind::Program { statements, pkgdefs, has_unnamed_package } = self.s.ast.kind_mut(program) {
            *statements = pkg_statements;
            pkgdefs.extend(pkg_defs);
            *has_unnamed_package = has_unnamed;
        }
        if let Some((iprog, _ictx, _)) = implicit {
            let inc = self.fac(&mut mc, 0, |f| {
                let spec = f.literal_string("implicitImports", 0);
                let inc = f.include_directive(spec, iprog);
                f.statement_list(None, Some(inc))
            });
            let items = self.s.ast.list_items(inc).to_vec();
            if let Some(v) = self.s.ast.list_items_mut(pkg_statements) {
                for (k, it) in items.into_iter().enumerate() {
                    v.insert(k, it);
                }
            }
            // The directive's context is the implicit-imports unit's.
            if let Some(&d) = self.s.ast.list_items(pkg_statements).first()
                && let Some(c) = self.s.nodes.get(iprog).and_then(|x| x.cx)
            {
                self.s.nodes.d(d).cx = Some(c);
            }
        }
        mc.in_movieclip_class = false;
    }

    /// `handleFrameScripts(cx, classBody, ctor)`.
    fn handle_frame_scripts(&mut self, mc: &mut Mcm, t: &TimelinePlug, class_body: NodeId, ctor: Option<NodeId>) {
        // 1. parse every include
        let prefix = if mc.package_name.is_empty() { mc.classname.clone() } else { format!("{}.{}", mc.package_name, mc.classname) };
        mc.units.clear();
        for inc in &t.includes {
            let q = format!("{prefix}::{}", inc.name);
            let unit = self.mc_parse_unit(mc, &inc.name, Some(q), &inc.text);
            mc.units.push(unit);
        }
        // 2. turn them into methods
        let n = mc.units.len();
        let mut i = 0;
        while i < n {
            let inc = &t.includes[i];
            mc.fs_stack.push(inc.hoisting);
            let Some((prog, pcx, mark)) = mc.units[i] else {
                mc.fs_stack.pop();
                i += 1;
                continue;
            };
            let Kind::Program { statements: stmts, .. } = *self.s.ast.kind(prog) else {
                mc.fs_stack.pop();
                i += 1;
                continue;
            };
            let is_ctor_inc = inc.name == mc.classname;
            let ctor_body = ctor.and_then(|c| match self.s.ast.kind(c) {
                Kind::FunctionDefinition { fexpr, .. } => match self.s.ast.kind(*fexpr) {
                    Kind::FunctionCommon(fc) => fc.body,
                    _ => None,
                },
                _ => None,
            });
            if is_ctor_inc && let Some(body) = ctor_body {
                if let Some(v) = self.s.ast.list_items_mut(body) {
                    v.insert(0, stmts);
                }
                if i + 1 < n
                    && let Some((nprog, _, _)) = mc.units[i + 1]
                {
                    let Kind::Program { statements: nstmts, .. } = *self.s.ast.kind(nprog) else { unreachable!() };
                    self.insert_before_return(nstmts, body);
                    // Walked in the current include's context, with the function stack [false].
                    let saved = self.s.cx.cur;
                    self.s.cx.cur = pcx;
                    self.mc_walk(mc, t, nstmts);
                    self.s.cx.cur = saved;
                    i += 1;
                }
                mc.fs_stack.pop();
                i += 1;
                continue;
            }
            let name = inc.name.clone();
            let fdef = self.fac(mc, mark, |f| {
                let id = f.identifier(&name, 0);
                let fname = f.function_name(T::Empty, id);
                let sig = f.function_signature(None, None, 0);
                let fc = f.function_common(Some(id), sig, Some(stmts), 0);
                (f.function_definition(None, fname, fc), fc)
            });
            let (fdef, fc) = fdef;
            self.s.nodes.d(fdef).cx = Some(pcx);
            self.s.nodes.d(fc).cx = Some(pcx);
            if is_ctor_inc
                && ctor.is_none()
                && i + 1 < n
                && let Some((nprog, _, _)) = mc.units[i + 1]
            {
                let Kind::Program { statements: nstmts, .. } = *self.s.ast.kind(nprog) else { unreachable!() };
                let body = match self.s.ast.kind(fc) {
                    Kind::FunctionCommon(c) => c.body,
                    _ => None,
                };
                if let Some(body) = body {
                    self.insert_before_return(nstmts, body);
                }
                i += 1;
            }
            if let Some(v) = self.s.ast.list_items_mut(class_body) {
                v.push(fdef);
            }
            let saved = self.s.cx.cur;
            self.s.cx.cur = pcx;
            self.mc_walk(mc, t, fdef);
            self.s.cx.cur = saved;
            mc.fs_stack.pop();
            i += 1;
        }
        // 3. hoisted definitions at the top, in order
        let hoisted = mc.hoisted.clone();
        if let Some(v) = self.s.ast.list_items_mut(class_body) {
            for &h in hoisted.iter().rev() {
                v.insert(0, h);
            }
        }
        // 4. stage instances and initScriptString
        let mut sb = String::new();
        for (name, ty) in &t.instances {
            if mc.variable_names.contains(name) {
                continue;
            }
            if ty.contains('.') {
                sb.push_str(&format!("import {ty};\n"));
            }
            sb.push_str(&format!("var {name}:{ty};\n"));
        }
        if let Some(init) = &t.init_script {
            sb.push_str(init);
        }
        if !sb.is_empty()
            && let Some((tp, _, _)) = self.mc_parse_unit(mc, "tempInit", None, sb.as_bytes())
        {
            let Kind::Program { statements: tstmts, .. } = *self.s.ast.kind(tp) else { return };
            let items = self.s.ast.list_items(tstmts).to_vec();
            for &s in &items {
                if matches!(self.s.ast.kind(s), Kind::VariableDefinition { .. }) {
                    self.add_public_attribute(mc, s);
                }
            }
            for &s in items.iter().rev() {
                if matches!(self.s.ast.kind(s), Kind::VariableDefinition { .. }) {
                    self.add_public_attribute(mc, s);
                }
                if let Some(v) = self.s.ast.list_items_mut(class_body) {
                    v.insert(0, s);
                }
            }
        }
    }

    /// `insertBeforeReturn(stmts, items)`: before a final `return`, or not at all.
    fn insert_before_return(&mut self, stmts: NodeId, list: NodeId) {
        let items = self.s.ast.list_items(list).to_vec();
        let Some(&last) = items.last() else { return };
        if matches!(self.s.ast.kind(last), Kind::Return { .. })
            && let Some(v) = self.s.ast.list_items_mut(list)
        {
            let n = v.len();
            v.insert(n - 1, stmts);
        }
    }

    /// `addPublicAttribute` for a variable or function definition: a fresh `public` attribute
    /// list (a MemberExpression), also set on the bindings and as the names' qualifier.
    fn add_public_attribute(&mut self, mc: &mut Mcm, def: NodeId) {
        let attrs = self.fac(mc, 0, |f| {
            let id = f.identifier("public", 0);
            let g = f.get_expression(id);
            let m = f.member_expression(None, g);
            f.attribute_list(m, None)
        });
        match self.s.ast.kind(def).clone() {
            Kind::FunctionDefinition { name, .. } => {
                if let Kind::FunctionDefinition { attrs: a, .. } = self.s.ast.kind_mut(def) {
                    *a = Some(attrs);
                }
                if let Kind::FunctionName { identifier, .. } = *self.s.ast.kind(name)
                    && let Kind::QualifiedIdentifier { qualifier, .. } = self.s.ast.kind_mut(identifier)
                {
                    *qualifier = Some(attrs);
                }
            }
            Kind::VariableDefinition { list, .. } => {
                if let Kind::VariableDefinition { attrs: a, .. } = self.s.ast.kind_mut(def) {
                    *a = Some(attrs);
                }
                let items = match self.s.ast.kind(list) {
                    Kind::List { items } => items.clone(),
                    _ => vec![list],
                };
                for b in items {
                    let Kind::VariableBinding { variable, .. } = *self.s.ast.kind(b) else { continue };
                    if let Kind::VariableBinding { attrs: a, .. } = self.s.ast.kind_mut(b) {
                        *a = Some(attrs);
                    }
                    if let Kind::TypedIdentifier { identifier, .. } = *self.s.ast.kind(variable)
                        && let Kind::QualifiedIdentifier { qualifier, .. } = self.s.ast.kind_mut(identifier)
                    {
                        *qualifier = Some(attrs);
                    }
                }
            }
            _ => {}
        }
    }

    /// `hoistVariableDefinition`: the class gets `public var` of every binding (kept ones
    /// first, then the initialized ones); returns the assignments that stay in the frame.
    /// `hoistFunctionDefinition` (dialect 9 only): the class gets `public var f:Function`, and
    /// the frame body starts with `f = function anonymous(…) {…};` (the function's body
    /// shared, so it gains a second synthetic return). Returns that statement.
    fn hoist_function_definition(&mut self, mc: &mut Mcm, def: NodeId) -> Option<NodeId> {
        let Kind::FunctionDefinition { fexpr, .. } = *self.s.ast.kind(def) else { return None };
        let Kind::FunctionCommon(fc) = self.s.ast.kind(fexpr).clone() else { return None };
        let fcx = self.s.nodes.get(fexpr).and_then(|d| d.cx);
        let r = self.fac(mc, 0, |f| {
            let fid = f.identifier("Function", 0);
            let g = f.get_expression(fid);
            let ty = f.member_expression(None, g);
            let t = f.typed_identifier(fc.identifier, Some(ty));
            let nfc = f.function_common(None, fc.signature, fc.body, -1);
            let b = f.variable_binding(None, T::Var, t, None);
            let bl = f.list(None, Some(b));
            let tident = match f.ast().kind(t) {
                Kind::TypedIdentifier { identifier, .. } => *identifier,
                _ => t,
            };
            let name = f.ast().ident_name(tident).unwrap_or("").to_string();
            let id = f.identifier(&name, 0);
            let args = f.argument_list(None, Some(nfc));
            let g = f.get_expression(id);
            let tpos = f.ast().pos(t) as i32;
            let set = f.set_expression_from_get(g, args, false, tpos)?;
            let me = f.member_expression(None, set);
            let l = f.list(None, Some(me));
            let es = f.expression_statement(l);
            let vd = f.variable_definition(None, T::Var, bl);
            Ok::<_, as3c_syntax::diag::Abort>((es, vd, nfc))
        });
        match r {
            Ok((es, vd, nfc)) => {
                if fcx.is_some() {
                    self.s.nodes.d(nfc).cx = fcx;
                }
                self.s.nodes.d(vd).cx = Some(self.s.cx.cur);
                self.add_public_attribute(mc, vd);
                mc.hoisted.push(vd);
                Some(es)
            }
            Err(_) => {
                self.s.cx.abort = true;
                None
            }
        }
    }

    fn hoist_variable_definition(&mut self, mc: &mut Mcm, v: NodeId) -> Option<NodeId> {
        let Kind::VariableDefinition { list, .. } = *self.s.ast.kind(v) else { return None };
        let items = match self.s.ast.kind(list) {
            Kind::List { items } => items.clone(),
            _ => vec![list],
        };
        let mut keep: Option<NodeId> = None;
        let mut ids: Vec<NodeId> = Vec::new();
        let mut inits: Vec<NodeId> = Vec::new();
        let mut kept_bindings = Vec::new();
        for it in items {
            let Kind::VariableBinding { variable, initializer, kind, .. } = *self.s.ast.kind(it) else { continue };
            let Kind::TypedIdentifier { identifier, .. } = *self.s.ast.kind(variable) else { continue };
            if let Some(name) = self.s.ast.ident_name(identifier) {
                mc.variable_names.insert(name.to_string());
            }
            match initializer {
                Some(init) if kind != T::Const => {
                    ids.push(variable);
                    inits.push(init);
                }
                _ => kept_bindings.push(it),
            }
        }
        let mut result = None;
        let r = self.fac(mc, 0, |f| {
            for b in kept_bindings {
                keep = Some(f.list(keep, Some(b)));
            }
            if !ids.is_empty() && ids.len() == inits.len() {
                for &t in &ids {
                    let nb = f.variable_binding(None, T::Var, t, None);
                    keep = Some(f.list(keep, Some(nb)));
                }
                for (k, &t) in ids.iter().enumerate() {
                    let tident = match f.ast().kind(t) {
                        Kind::TypedIdentifier { identifier, .. } => *identifier,
                        _ => t,
                    };
                    let name = f.ast().ident_name(tident).unwrap_or("").to_string();
                    let tpos = f.ast().pos(t) as i32;
                    let id = f.identifier(&name, 0);
                    let args = f.argument_list(None, Some(inits[k]));
                    let g = f.get_expression(id);
                    let set = f.set_expression_from_get(g, args, false, tpos)?;
                    let me = f.member_expression(None, set);
                    let l = f.list(None, Some(me));
                    let es = f.expression_statement(l);
                    result = Some(f.list(result, Some(es)));
                }
            }
            Ok::<_, as3c_syntax::diag::Abort>(keep.map(|k| f.variable_definition(None, T::Var, k)))
        });
        match r {
            Ok(Some(nd)) => {
                if let Some(c) = self.s.nodes.get(v).and_then(|d| d.cx).or(Some(self.s.cx.cur)) {
                    self.s.nodes.d(nd).cx = Some(c);
                }
                self.add_public_attribute(mc, nd);
                mc.hoisted.push(nd);
            }
            Ok(None) => {}
            Err(_) => self.s.cx.abort = true,
        }
        result
    }

    /// MovieClipMaker's walk (its `evaluate` methods): hoisting in statement lists, the
    /// function and frame-script stacks, stage-instance names, metadata to hoist, and on the
    /// provided-class path the class itself.
    fn mc_walk(&mut self, mc: &mut Mcm, t: &TimelinePlug, n: NodeId) {
        if self.s.cx.abort {
            return;
        }
        match self.s.ast.kind(n).clone() {
            Kind::StatementList { .. } => self.mc_statement_list(mc, t, n),
            Kind::PackageDefinition { name, statements, .. } => {
                mc.inside_package_def = true;
                self.mc_walk(mc, t, name);
                mc.inside_package_def = false;
                if let Some(st) = statements {
                    let items = self.s.ast.list_items(st).to_vec();
                    if items.len() > 2 {
                        for &it in &items[1..items.len() - 1] {
                            self.mc_walk(mc, t, it);
                        }
                    }
                }
                mc.current_package_name.clear();
            }
            Kind::PackageName { id: Some(i), .. } => self.mc_walk(mc, t, i),
            Kind::PackageIdentifiers { list, .. } => {
                if mc.inside_package_def {
                    mc.current_package_name.clear();
                }
                for id in list {
                    if mc.inside_package_def {
                        if !mc.current_package_name.is_empty() {
                            mc.current_package_name.push('.');
                        }
                        mc.current_package_name.push_str(self.s.ast.ident_name(id).unwrap_or(""));
                    }
                }
            }
            Kind::ClassDefinition { binary: false, name, statements, .. } => self.mc_class(mc, t, n, name, statements),
            Kind::FunctionDefinition { binary: false, fexpr, .. } => {
                mc.fn_stack.push(true);
                self.mc_walk(mc, t, fexpr);
                mc.fn_stack.pop();
            }
            Kind::FunctionCommon(fc) => {
                let s = &mc.fn_stack;
                let pushed = mc.in_frame_script() && s.len() == 3 && s[2] && s[1] && !s[0];
                if pushed {
                    mc.fs_stack.push(false);
                }
                mc.fn_stack.push(true);
                if let Some(b) = fc.body {
                    self.mc_walk(mc, t, b);
                }
                mc.fn_stack.pop();
                if pushed {
                    mc.fs_stack.pop();
                }
            }
            Kind::VariableDefinition { list, .. } => {
                if mc.in_frame_script() {
                    self.hoist_variable_definition(mc, n);
                } else {
                    self.mc_walk(mc, t, list);
                }
            }
            Kind::List { items } => {
                for i in items {
                    self.mc_walk(mc, t, i);
                }
            }
            Kind::VariableBinding { variable, initializer, .. } => {
                if let Kind::TypedIdentifier { identifier, .. } = *self.s.ast.kind(variable)
                    && mc.in_movieclip_class
                    && !mc.in_function_def()
                    && let Some(name) = self.s.ast.ident_name(identifier)
                {
                    mc.variable_names.insert(name.to_string());
                }
                if let Some(i) = initializer {
                    self.mc_walk(mc, t, i);
                }
            }
            Kind::MetaData { def, .. } => {
                if mc.in_frame_script() {
                    let mut mde = crate::sema::metadata::MetaDataEvaluator::new(false, false);
                    mde.metadata_node(&mut self.s, n);
                    let id = self.s.nodes.get(n).and_then(|d| d.metadata.as_ref()).map(|m| self.s.cx.str(m.id).to_string());
                    if id.as_deref().is_some_and(|i| HOIST_METADATA.contains(&i)) {
                        if let Some(d) = def {
                            if let Some(v) = self.s.ast.metadata.get_mut(&d) {
                                v.retain(|&m| m != n);
                            }
                            if let Kind::MetaData { def, .. } = self.s.ast.kind_mut(n) {
                                *def = None;
                            }
                        }
                        mc.metadata_to_hoist.push(n);
                    }
                }
            }
            Kind::If { then, els, .. } => {
                for s in [then, els].into_iter().flatten() {
                    self.mc_walk(mc, t, s);
                }
            }
            Kind::Switch { statements: Some(s), .. } => self.mc_walk(mc, t, s),
            Kind::Do { stmt, .. } | Kind::While { stmt, .. } | Kind::With { stmt, .. } => {
                if let Some(s) = stmt {
                    self.mc_walk(mc, t, s);
                }
            }
            Kind::For { init, stmt, .. } => {
                for s in [init, stmt].into_iter().flatten() {
                    self.mc_walk(mc, t, s);
                }
            }
            Kind::Labeled { statement, .. } => self.mc_walk(mc, t, statement),
            Kind::Try { tryblock, catchlist, finallyblock } => {
                self.mc_walk(mc, t, tryblock);
                for s in [catchlist, finallyblock].into_iter().flatten() {
                    self.mc_walk(mc, t, s);
                }
            }
            Kind::CatchClause { statements: Some(s), .. } => self.mc_walk(mc, t, s),
            Kind::FinallyClause { statements, .. } => self.mc_walk(mc, t, statements),
            _ => {}
        }
    }

    /// `evaluate(StatementListNode)`: in a frame script, top-level `var`, `function` and
    /// `import` definitions move to the class.
    fn mc_statement_list(&mut self, mc: &mut Mcm, t: &TimelinePlug, list: NodeId) {
        let mut i = 0;
        while i < self.s.ast.list_items(list).len() {
            let s = self.s.ast.list_items(list)[i];
            let mut hoisted = false;
            if self.s.ast.is_definition(s) && mc.in_frame_script() {
                match self.s.ast.kind(s) {
                    Kind::ImportDirective { .. } => {
                        hoisted = true;
                        mc.hoisted.push(s);
                        let e = self.s.ast.empty_statement();
                        self.s.ast.list_items_mut(list).unwrap()[i] = e;
                    }
                    Kind::FunctionDefinition { .. } if self.s.cx.dialect_is(9) => {
                        hoisted = true;
                        let assign = self.hoist_function_definition(mc, s);
                        let e = self.s.ast.empty_statement();
                        let items = self.s.ast.list_items_mut(list).unwrap();
                        items[i] = e;
                        // Inserted first; the index isn't adjusted (the next one is this slot).
                        if let Some(a) = assign {
                            items.insert(0, a);
                        }
                    }
                    Kind::FunctionDefinition { .. } => {
                        hoisted = true;
                        self.add_public_attribute(mc, s);
                        mc.hoisted.push(s);
                        let e = self.s.ast.empty_statement();
                        self.s.ast.list_items_mut(list).unwrap()[i] = e;
                    }
                    Kind::VariableDefinition { .. } => {
                        hoisted = true;
                        let assigns = self.hoist_variable_definition(mc, s);
                        let r = match assigns {
                            Some(a) => a,
                            None => self.s.ast.empty_statement(),
                        };
                        self.s.ast.list_items_mut(list).unwrap()[i] = r;
                    }
                    _ => {}
                }
            }
            if hoisted {
                mc.fs_stack.push(false);
            }
            self.mc_walk(mc, t, s);
            if hoisted {
                mc.fs_stack.pop();
            }
            i += 1;
        }
    }

    /// `evaluate(ClassDefinitionNode)`: on the provided-class path, the plug's class gets the
    /// frame scripts, stage instances and hoisted metadata.
    fn mc_class(&mut self, mc: &mut Mcm, t: &TimelinePlug, cls: NodeId, name: NodeId, statements: Option<NodeId>) {
        mc.in_movieclip_class = false;
        if (mc.current_package_name.is_empty() && mc.package_name.is_empty()) || mc.current_package_name == mc.package_name {
            mc.in_movieclip_class = mc.class_provided && self.s.ast.ident_name(name) == Some(mc.classname.as_str());
        }
        if let Some(st) = statements {
            self.mc_walk(mc, t, st);
        }
        if !mc.in_movieclip_class {
            return;
        }
        let body = match statements {
            Some(s) => s,
            None => {
                let e = self.s.ast.empty_statement();
                let sl = self.fac(mc, 0, |f| f.statement_list(None, Some(e)));
                if let Kind::ClassDefinition { statements, .. } = self.s.ast.kind_mut(cls) {
                    *statements = Some(sl);
                }
                sl
            }
        };
        let mut ctor = None;
        for &s in self.s.ast.list_items(body) {
            if !self.s.ast.is_definition(s) {
                continue;
            }
            if let Kind::FunctionDefinition { name: fname, .. } = *self.s.ast.kind(s)
                && let Kind::FunctionName { identifier, .. } = *self.s.ast.kind(fname)
                && self.s.ast.ident_name(identifier) == Some(mc.classname.as_str())
            {
                ctor = Some(s);
                break;
            }
        }
        self.handle_frame_scripts(mc, t, body, ctor);
        for md in mc.metadata_to_hoist.clone() {
            self.s.ast.metadata.entry(cls).or_default().push(md);
            if let Kind::MetaData { def, .. } = self.s.ast.kind_mut(md) {
                *def = Some(cls);
            }
        }
        mc.in_movieclip_class = false;
    }
}

/// Parse a timeline spec (the `-Dtimelines` format of the harness that runs legacy 5.5's compiler,
/// not in this repository): the plugs, and the implicit-import script if one is named.
/// `read` reads a file named in the spec; `@` in a `filename` stands for `root` (the spec's
/// folder).
pub fn parse_spec(text: &str, root: &str, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<(Vec<TimelinePlug>, Option<Vec<u8>>), String> {
    let get = |name: &str| read(name).ok_or_else(|| format!("cannot read {name}"));
    let mut out = Vec::new();
    let mut implicit = None;
    let mut cur: Option<TimelinePlug> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        let arg = |i: usize| f.get(i).copied().ok_or_else(|| format!("bad line: {line}"));
        match (f[0], cur.as_mut()) {
            ("implicit", _) => implicit = Some(get(arg(1)?)?),
            ("plug", _) => cur = Some(TimelinePlug { classname: arg(1)?.into(), filename: arg(1)?.into(), ..Default::default() }),
            ("provided", Some(p)) => p.class_provided = true,
            ("base", Some(p)) => p.base_classname = arg(1)?.into(),
            ("filename", Some(p)) => p.filename = arg(1)?.replace('@', root),
            ("script", Some(p)) => p.script = get(arg(1)?)?,
            ("init", Some(p)) => p.init_script = Some(String::from_utf8_lossy(&get(arg(1)?)?).into_owned()),
            ("instance", Some(p)) => p.instances.push((arg(1)?.into(), arg(2)?.into())),
            ("include", Some(p)) => p.includes.push(TimelineInclude { name: arg(1)?.into(), hoisting: arg(2)? == "1", text: get(arg(3)?)? }),
            ("exportInFirstFrame" | "linkedToLibrarySymbol" | "inLoaderFrame", Some(_)) => {}
            ("end", Some(_)) => {
                let mut p = cur.take().unwrap();
                if p.class_provided && p.script.is_empty() {
                    let rel = p.filename.strip_prefix(root).unwrap_or(&p.filename).trim_start_matches('/').to_string();
                    p.script = get(&rel)?;
                }
                out.push(p);
            }
            _ => return Err(format!("bad line: {line}")),
        }
    }
    Ok((out, implicit))
}
