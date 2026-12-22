//! Flex's metadata checks as legacy 5.5's batch compiler runs them on every source plug:
//! `flex2.compiler.as3.SyntaxTreeEvaluator` right after parsing, and `StyleExtension.parse1`
//! (`StyleEvaluator`) after `EmbedExtension.parse1`. Besides their errors and warnings they add
//! type names to the unit's expressions set (`[Event(type=…)]`, `[ArrayElementType]`,
//! `[InstanceType]`, `[HostComponent]`, `[Style(type=…)]`), which `resolveExpression` resolves as
//! "e" dependencies (`resolveMultiNameDependencies(plug, "e")`), so those classes are compiled and
//! linked.
//!
//! Not ported: `[ResourceBundle]` on a variable without a value gets its warning and type check
//! but not the initializer Flex writes into it (`ResourceBundle(ApplicationDomain.currentDomain
//! .getResourceBundle(…))`, a Flex framework class), nor the hoisting of such metadata from a
//! local variable to its function; metadata inside function bodies is not looked at.

use super::*;
use as3c_syntax::Kind;
use as3c_syntax::ast::SelKind;
use as3c_syntax::token::T;

/// `SyntaxTreeEvaluator.isFlexMetaData`.
const FLEX_METADATA: &[&str] = &[
    "AccessibilityClass",
    "ArrayElementType",
    "Bindable",
    "ChangeEvent",
    "CollapseWhiteSpace",
    "DefaultProperty",
    "Deprecated",
    "Effect",
    "Embed",
    "Event",
    "Frame",
    "HostComponent",
    "IconFile",
    "Inspectable",
    "InstanceType",
    "Managed",
    "Mixin",
    "NonCommittingChangeEvent",
    "PercentProxy",
    "RequiresLicense",
    "RemoteClass",
    "ResourceBundle",
    "Style",
    "SWF",
    "Transient",
];

/// A metadata node as `MetaDataNode` answers: its id and (key, value) pairs.
struct Md {
    node: NodeId,
    id: String,
    values: Vec<(Option<String>, String)>,
    def: Option<NodeId>,
}

impl Md {
    fn count(&self) -> usize {
        self.values.len()
    }
    /// `getValue(int)`: `None` past the end, where ASC throws.
    fn at(&self, i: usize) -> Option<&str> {
        self.values.get(i).map(|(_, v)| v.as_str())
    }
    fn get(&self, key: &str) -> Option<&str> {
        self.values.iter().find(|(k, _)| k.as_deref() == Some(key)).map(|(_, v)| v.as_str())
    }
}

/// `SyntaxTreeEvaluator`'s per-unit state.
#[derive(Default)]
struct Ste {
    icon: Option<String>,
    host_component: bool,
    skin_states: Vec<String>,
    /// A Java exception was thrown (`getValue(0)` of an empty metadata, a null definition).
    thrown: bool,
}

/// `NameFormatter.toMultiName`, in colon form (`pkg:Name`, or `Name`).
fn multi_name(n: &str) -> String {
    let dotted: String = n.chars().map(|c| if c == ':' || c == '/' { '.' } else { c }).collect();
    match dotted.rfind('.') {
        Some(i) => format!("{}:{}", &n[..i], &n[i + 1..]),
        None => n.to_string(),
    }
}

impl Batch<'_> {
    fn md(&self, n: NodeId) -> Option<Md> {
        let Kind::MetaData { def, .. } = self.s.ast.kind(n) else { return None };
        let md = self.s.nodes.get(n).and_then(|d| d.metadata.as_ref())?;
        Some(Md {
            node: n,
            id: self.s.cx.str(md.id).to_string(),
            values: md.values.iter().map(|(k, v)| (k.map(|k| self.s.cx.str(k).to_string()), self.s.cx.str(*v).to_string())).collect(),
            def: *def,
        })
    }

    fn add_expression(&mut self, p: usize, name: &str) {
        let n = multi_name(name);
        self.plugs[p].expressions.put(qname_hash(&n), n);
    }

    fn flex_warning(&mut self, pos: i32, msg: String) {
        self.s.cx.localized(pos, msg, 0, true);
    }

    fn statements(&self, list: NodeId) -> Vec<NodeId> {
        self.s.ast.list_items(list).to_vec()
    }

    /// `SyntaxTreeEvaluator` over a source plug (after its MetaDataEvaluator step).
    pub(super) fn syntax_tree_evaluate(&mut self, p: usize) {
        let Some(prog) = self.plugs[p].program else { return };
        let Kind::Program { statements, .. } = self.s.ast.kind(prog) else { return };
        let items = self.statements(*statements);
        let mut st = Ste::default();
        self.with_ctx(p, |b| b.ste_list(p, &items, None, &mut st));
        if st.thrown {
            // The exception leaves the batch compiler's parse.
            self.s.cx.abort = true;
        }
    }

    fn ste_list(&mut self, p: usize, items: &[NodeId], mut class: Option<&mut StClass>, st: &mut Ste) {
        for &n in items {
            if st.thrown {
                return;
            }
            match self.s.ast.kind(n).clone() {
                Kind::MetaData { .. } => self.ste_metadata(p, n, st),
                Kind::ClassDefinition { name, statements, .. } => {
                    let mut c = StClass { name: self.s.ast.ident_name(name).unwrap_or("").to_string(), ..Default::default() };
                    if let Some(s) = statements {
                        let inner = self.statements(s);
                        self.ste_list(p, &inner, Some(&mut c), st);
                    }
                }
                Kind::StatementList { items, .. } => self.ste_list(p, &items, class.as_deref_mut(), st),
                Kind::FunctionDefinition { name, .. } => {
                    if let Some(c) = class.as_deref_mut() {
                        self.ste_function(n, name, c);
                    }
                }
                _ => {}
            }
        }
    }

    /// `evaluate(FunctionDefinitionNode)`: a second constructor; a getter and setter pair's
    /// repeated argument-less Flex metadata.
    fn ste_function(&mut self, n: NodeId, name: NodeId, c: &mut StClass) {
        let Kind::FunctionName { kind, identifier } = self.s.ast.kind(name).clone() else { return };
        let fname = self.s.ast.ident_name(identifier).unwrap_or("").to_string();
        if fname == c.name {
            if c.seen_constructor {
                let pos = self.s.ast.pos(n) as i32;
                self.flex_error(pos, "Multiple constructor definitions found. Constructor may not be defined in <Script/> code.".into());
            } else {
                c.seen_constructor = true;
            }
            return;
        }
        if kind != T::Get && kind != T::Set {
            return;
        }
        match c.functions.iter().position(|(f, _)| *f == fname) {
            Some(i) => {
                let other = c.functions[i].1;
                let (getter, setter) = if kind == T::Get { (n, other) } else { (other, n) };
                self.accessor_metadata(&c.name.clone(), &fname, getter, setter);
            }
            None => c.functions.push((fname, n)),
        }
    }

    /// The metadata annotating a definition, in order.
    fn metadata_of(&self, def: NodeId) -> Vec<Md> {
        let (first, last) = (0, self.s.ast.nodes.len());
        (first..last)
            .map(|i| NodeId(i as u32))
            .filter(|&m| matches!(self.s.ast.kind(m), Kind::MetaData { def: Some(d), .. } if *d == def))
            .filter_map(|m| self.md(m))
            .collect()
    }

    fn accessor_metadata(&mut self, class: &str, fname: &str, getter: NodeId, setter: NodeId) {
        let g = self.metadata_of(getter);
        let s = self.metadata_of(setter);
        for gm in &g {
            for sm in &s {
                if gm.id == sm.id && FLEX_METADATA.contains(&sm.id.as_str()) && gm.count() == 0 && sm.count() == 0 {
                    let pos = self.s.ast.pos(sm.node) as i32;
                    self.flex_warning(pos, format!("Duplicate '{}' metadata on {class}'s '{fname}' getter and setter.", sm.id));
                }
            }
        }
    }

    /// `evaluate(MetaDataNode)`.
    fn ste_metadata(&mut self, p: usize, n: NodeId, st: &mut Ste) {
        let Some(md) = self.md(n) else { return };
        let pos = self.s.ast.pos(n) as i32;
        let on_class = md.def.is_some_and(|d| matches!(self.s.ast.kind(d), Kind::ClassDefinition { .. }));
        let need = |v: Option<&str>, st: &mut Ste| -> Option<String> {
            if v.is_none() {
                st.thrown = true;
            }
            v.map(str::to_string)
        };
        match (on_class, md.id.as_str()) {
            (_, "ResourceBundle") if md.count() == 0 => self.flex_error(pos, "ResourceBundle metadata must provide a bundle name.".into()),
            (true, "ResourceBundle") => {}
            (false, "ResourceBundle") => self.resource_bundle_var(&md, pos),
            (true, "Effect") => {
                if md.get("name").is_none() {
                    need(md.at(0), st);
                }
            }
            (true, "AccessibilityClass") => {
                if md.get("implementation").is_none() {
                    self.flex_error(pos, "[AccessibilityClass] must define an 'implementation' property specifying a type name.".into());
                }
            }
            (true, "IconFile") => {
                let Some(icon) = need(md.at(0), st) else { return };
                match &st.icon {
                    None => st.icon = Some(icon),
                    Some(first) if *first != icon => {
                        let source = self.s.cx.ctxs.get(self.s.cx.cur).map(|c| c.origin.clone()).unwrap_or_default();
                        self.flex_error(
                            pos,
                            format!(
                                "IconFile metadata should not be set more than once in a file. Set to both '{first}' and '{icon}' within {source}."
                            ),
                        );
                    }
                    Some(_) => {}
                }
            }
            (true, "Event") => {
                if let Some(t) = md.get("type") {
                    self.add_expression(p, t);
                }
            }
            (true, "HostComponent") => {
                if md.count() != 1 {
                    self.flex_error(pos, "[HostComponent] must specify a type name.".into());
                } else if st.host_component {
                    self.flex_error(pos, "Only one [HostComponent] allowed.".into());
                } else {
                    st.host_component = true;
                    let t = md.at(0).unwrap_or("").to_string();
                    self.add_expression(p, &t);
                }
            }
            (true, "SkinState") => {
                let Some(state) = need(md.at(0), st) else { return };
                if st.skin_states.contains(&state) {
                    self.flex_error(pos, format!("Duplicate declaration of SkinState '{state}'."));
                } else {
                    st.skin_states.push(state);
                }
            }
            (false, "ArrayElementType" | "InstanceType") => {
                if md.count() == 1 {
                    let t = md.at(0).unwrap_or("").to_string();
                    self.add_expression(p, &t);
                } else {
                    self.flex_error(pos, format!("[{}] must specify a type name.", md.id));
                }
            }
            (false, "PercentProxy") => {
                if md.count() != 1 {
                    self.flex_error(pos, "[PercentProxy] must specify a property name.".into());
                }
            }
            (false, "SkinPart") => {
                let Some(def) = md.def else {
                    st.thrown = true;
                    return;
                };
                if !self.has_public(def) {
                    let dpos = self.s.ast.pos(def) as i32;
                    self.flex_error(dpos, "Skin parts must be public.".into());
                }
            }
            _ => {}
        }
    }

    /// `NodeMagic.getAttributes(def).contains("public")`.
    fn has_public(&self, def: NodeId) -> bool {
        let attrs = match self.s.ast.kind(def) {
            Kind::VariableDefinition { attrs, .. } | Kind::FunctionDefinition { attrs, .. } | Kind::ClassDefinition { attrs, .. } => *attrs,
            _ => None,
        };
        let Some(attrs) = attrs else { return false };
        let mut names = Vec::new();
        for &a in self.s.ast.list_items(attrs) {
            match self.s.ast.kind(a) {
                Kind::List { items } => names.extend(items.iter().filter_map(|&i| self.attr_name(i))),
                _ => names.extend(self.attr_name(a)),
            }
        }
        names.iter().any(|n| n == "public")
    }

    /// `NodeMagic.checkForIdentifier`.
    fn attr_name(&self, n: NodeId) -> Option<String> {
        match self.s.ast.kind(n) {
            Kind::MemberExpression { selector, .. } => match self.s.ast.kind(*selector) {
                Kind::Selector(s) if s.kind == SelKind::Get => s.expr.and_then(|e| self.s.ast.ident_name(e)).map(str::to_string),
                _ => None,
            },
            Kind::Identifier { name, .. } => Some(name.clone()),
            Kind::LiteralString { value, .. } => Some(value.to_string_lossy()),
            _ => None,
        }
    }

    /// `[ResourceBundle]` on a variable (`processResourceBundle(…, false)`), less the
    /// initializer it writes.
    fn resource_bundle_var(&mut self, md: &Md, pos: i32) {
        let Some(def) = md.def else {
            self.flex_error(pos, "ResourceBundle metadata is only supported on variables.".into());
            return;
        };
        match self.s.ast.kind(def).clone() {
            Kind::VariableDefinition { list, .. } => {
                let Some(&first) = self.s.ast.list_items(list).first() else { return };
                let Kind::VariableBinding { variable, initializer: None, .. } = self.s.ast.kind(first).clone() else { return };
                self.flex_warning(
                    pos,
                    "Variable level ResourceBundle metadata is deprecated.  Please use class level ResourceBundle metadata.".into(),
                );
                let ty = match self.s.ast.kind(variable) {
                    Kind::TypedIdentifier { ty: Some(t), .. } => self.type_name(*t),
                    _ => None,
                };
                if ty.as_deref() != Some("ResourceBundle") {
                    self.flex_error(pos, "A ResourceBundle variable must be typed to mx.resources.ResourceBundle.".into());
                }
            }
            Kind::FunctionDefinition { .. } => {}
            _ => self.flex_error(pos, "ResourceBundle metadata is only supported on variables.".into()),
        }
    }

    /// `NodeMagic.lookupType`: a type annotation's simple name.
    fn type_name(&self, t: NodeId) -> Option<String> {
        match self.s.ast.kind(t) {
            Kind::TypeExpression { expr, .. } => self.type_name(*expr),
            Kind::MemberExpression { base: None, selector } => match self.s.ast.kind(*selector) {
                Kind::Selector(s) => s.expr.and_then(|e| self.type_name(e)),
                _ => None,
            },
            Kind::Identifier { name, .. } => Some(name.clone()),
            _ => None,
        }
    }

    /// `StyleExtension.parse1`: `StyleEvaluator` over a unit with metadata and no styles yet.
    pub(super) fn style_evaluate(&mut self, p: usize) {
        if !self.plugs[p].styles.is_empty() {
            return;
        }
        let (first, last) = self.plugs[p].nodes;
        self.with_ctx(p, |b| {
            for i in first..last {
                let n = NodeId(i as u32);
                let Some(md) = b.md(n) else { continue };
                if md.id != "Style" {
                    continue;
                }
                let pos = b.s.ast.pos(n) as i32;
                if !md.def.is_some_and(|d| matches!(b.s.ast.kind(d), Kind::ClassDefinition { .. })) {
                    b.flex_error(pos, "[Style] must annotate a class.".into());
                    continue;
                }
                let name = md.get("name").map(str::to_string);
                if name.is_none() {
                    b.flex_error(pos, "[Style] metadata has missing 'name'.".into());
                }
                if let Some(t) = md.get("type") {
                    b.add_expression(p, t);
                }
                // Styles.addStyle: an inheriting style declared non-inheriting before, or the
                // other way round, conflicts.
                let inherit = md.get("inherit") == Some("yes");
                match b.plugs[p].styles.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, was)) if *was != inherit => {
                        let source = b.s.cx.ctxs.get(b.s.cx.cur).map(|c| c.origin.clone()).unwrap_or_default();
                        let style = name.clone().unwrap_or_else(|| "null".into());
                        b.flex_warning(pos, format!("Declaration of style '{style}' conflicts with previous declaration in {source}."));
                    }
                    Some((_, was)) => *was = inherit,
                    None => b.plugs[p].styles.push((name, inherit)),
                }
            }
        });
    }

    /// `resolveMultiNameDependencies(plug, "e")`: the unit's expression names, each looked up
    /// with `findDefinition` and taken out of the set whether found or not.
    pub(super) fn resolve_expression_names(&mut self, p: usize) {
        if self.errors() > 0 || self.plugs[p].expressions.is_empty() {
            return;
        }
        let names = self.plugs[p].expressions.keys();
        self.plugs[p].expressions = java_map::JMap::with_capacity(self.opts.java_maps, 8);
        let mut found = Vec::new();
        for n in names {
            if let Some(d) = self.find_definition(&n) {
                found.push((d, n));
            }
        }
        for (d, n) in found {
            if d != p {
                self.record_dep(p, Dep::E, &n);
            }
            let w = self.fresh_weight();
            self.add_dependency(p, d, Dep::E, w);
        }
    }
}

/// `SyntaxTreeEvaluator`'s per-class state.
#[derive(Default)]
struct StClass {
    name: String,
    seen_constructor: bool,
    /// `functionMap`: getters and setters by name, waiting for their pair.
    functions: Vec<(String, NodeId)>,
}
