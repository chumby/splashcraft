//! ASC's `MetaDataEvaluator` (`macromedia.asc.parser`): reads `[Name(key="value", …)]` metadata
//! into id and values, attaches it to the slots of the definitions it annotates, and (when asked)
//! adds `__go_to_definition_help` position metadata. Plain ASC runs it only with `-md`; legacy
//! 5.5's batch compiler always runs `MetaDataEvaluator(true)` on source plugs.

use std::collections::HashMap;

use super::Sema;
use super::cx::SavedCtx;
use super::intern::Sym;
use super::world::*;
use as3c_syntax::ast::*;
use as3c_syntax::errors::{kError_InvalidMetaData, kError_MetaDataAttributesHasMoreThanOneElement};

pub const GO_TO_CTOR_DEFINITION_HELP: &str = "__go_to_ctor_definition_help";
pub const GO_TO_DEFINITION_HELP: &str = "__go_to_definition_help";

/// `KeylessValue` / `KeyValuePair`.
#[derive(Clone, Debug)]
enum MValue {
    Keyless(Sym),
    Pair(Sym, Sym),
}

#[derive(Debug, Default)]
pub struct MetaDataEvaluator {
    doing_class: bool,
    add_position: bool,
    add_file: bool,
    current: Option<NodeId>,
    in_include: HashMap<NodeId, bool>,
    include_prev: HashMap<NodeId, SavedCtx>,
}

impl MetaDataEvaluator {
    /// `MetaDataEvaluator(addGoToDefinitionHelpPosition, addGoToDefinitionHelpFile)`.
    pub fn new(add_position: bool, add_file: bool) -> MetaDataEvaluator {
        MetaDataEvaluator { add_position, add_file, ..Default::default() }
    }

    fn keyless(&self, s: &mut Sema, text: &str) -> Option<MValue> {
        Some(MValue::Keyless(s.cx.intern(text)))
    }

    /// The expression evaluators: what a metadata argument evaluates to.
    fn value(&mut self, s: &mut Sema, n: NodeId) -> Option<MValue> {
        match s.ast.kind(n).clone() {
            Kind::Identifier { name, .. } | Kind::QualifiedIdentifier { name, .. } => self.keyless(s, &name),
            Kind::LiteralBoolean(b) => self.keyless(s, if b { "true" } else { "false" }),
            Kind::LiteralNumber(v) => self.keyless(s, &v),
            Kind::LiteralString { value, .. } | Kind::LiteralRegExp(value) => Some(MValue::Keyless(s.cx.strs.intern16(value.units()))),
            Kind::LiteralNull => self.keyless(s, "null"),
            Kind::LiteralXml { list, .. } => self.value(s, list),
            Kind::MemberExpression { base, selector } => {
                if let Some(b) = base {
                    self.value(s, b);
                }
                self.value(s, selector)
            }
            Kind::Selector(sel) => match sel.kind {
                SelKind::Get => sel.expr.and_then(|e| self.value(s, e)),
                SelKind::Set { args, .. } => {
                    let name = match sel.expr.and_then(|e| self.value(s, e)) {
                        Some(MValue::Keyless(k)) => Some(k),
                        _ => None,
                    };
                    let value = match args.and_then(|a| self.value(s, a)) {
                        Some(MValue::Keyless(v)) => Some(v),
                        _ => None,
                    };
                    match (name, value) {
                        (Some(k), Some(v)) => Some(MValue::Pair(k, v)),
                        _ => None,
                    }
                }
                _ => None,
            },
            Kind::ArgumentList { items, .. } | Kind::List { items } => {
                let mut v = None;
                for i in items {
                    v = self.value(s, i);
                }
                v
            }
            Kind::Unary { expr, .. } => {
                self.value(s, expr);
                None
            }
            Kind::TypeExpression { expr, .. } => self.value(s, expr),
            _ => None,
        }
    }

    /// `evaluate(MetaDataNode)`: parse `data` into the node's id and values.
    pub(crate) fn metadata_node(&mut self, s: &mut Sema, n: NodeId) {
        self.current = Some(n);
        let Kind::MetaData { data, .. } = *s.ast.kind(n) else { return };
        if s.nodes.get(n).map(|d| d.metadata_parsed).unwrap_or(false) {
            // `node.data = null` after a parse: nothing to do.
            return;
        }
        let elements = match s.ast.kind(data) {
            Kind::LiteralArray { elements: Some(e) } => match s.ast.kind(*e) {
                Kind::ArgumentList { items, .. } | Kind::List { items } => Some(items.clone()),
                _ => None,
            },
            _ => None,
        };
        let Some(items) = elements else { return };
        if items.len() > 1 {
            let pos = s.ast.pos(n) as i32;
            s.cx.error(pos, kError_MetaDataAttributesHasMoreThanOneElement, &[]);
            return;
        }
        let Some(&first) = items.first() else { return };
        let Kind::MemberExpression { selector, .. } = *s.ast.kind(first) else {
            let pos = s.ast.pos(first) as i32;
            s.cx.error(pos, kError_InvalidMetaData, &[]);
            return;
        };
        let mut md: Option<MetaData> = s.nodes.get(n).and_then(|d| d.metadata.clone());
        if let Kind::Selector(sel) = s.ast.kind(selector).clone() {
            match sel.kind {
                SelKind::Call { args, .. } => {
                    if let Some(e) = sel.expr {
                        match self.value(s, e) {
                            Some(MValue::Keyless(id)) => md.get_or_insert_with(|| MetaData { id: Sym::EMPTY, values: Vec::new() }).id = id,
                            _ => {
                                // `((KeylessValue) …).obj` on null: ASC throws.
                                s.cx.abort = true;
                                return;
                            }
                        }
                    }
                    if let Some(args) = args {
                        let items = match s.ast.kind(args) {
                            Kind::ArgumentList { items, .. } | Kind::List { items } => items.clone(),
                            _ => Vec::new(),
                        };
                        let mut values = Vec::with_capacity(items.len());
                        for i in items {
                            match self.value(s, i) {
                                Some(MValue::Keyless(v)) => values.push((None, v)),
                                Some(MValue::Pair(k, v)) => values.push((Some(k), v)),
                                None => {
                                    let pos = s.ast.pos(i) as i32;
                                    s.cx.error(pos, kError_InvalidMetaData, &[]);
                                }
                            }
                        }
                        md.get_or_insert_with(|| MetaData { id: Sym::EMPTY, values: Vec::new() }).values = values;
                    }
                }
                SelKind::Get => {
                    if let Some(e) = sel.expr {
                        match self.value(s, e) {
                            Some(MValue::Keyless(id)) => md.get_or_insert_with(|| MetaData { id: Sym::EMPTY, values: Vec::new() }).id = id,
                            _ => {
                                s.cx.abort = true;
                                return;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let d = s.nodes.d(n);
        d.metadata = md;
        d.metadata_parsed = true;
    }

    pub fn eval(&mut self, s: &mut Sema, n: NodeId) {
        if s.cx.abort {
            return;
        }
        match s.ast.kind(n).clone() {
            Kind::Program { statements, pkgdefs, .. } => {
                for p in pkgdefs {
                    self.eval(s, p);
                }
                self.eval(s, statements);
            }
            Kind::StatementList { items, .. } => {
                for i in items {
                    self.eval(s, i);
                }
            }
            Kind::MetaData { .. } => self.metadata_node(s, n),
            Kind::IncludeDirective { .. } => self.include_directive(s, n),
            Kind::VariableDefinition { .. } => self.variable_definition(s, n),
            Kind::FunctionDefinition { binary: false, .. } => self.function_definition(s, n),
            Kind::ClassDefinition { binary: false, .. } => self.class_definition(s, n),
            _ => {}
        }
    }

    fn include_directive(&mut self, s: &mut Sema, n: NodeId) {
        let inside = self.in_include.get(&n).copied().unwrap_or(false);
        if !inside {
            self.in_include.insert(n, true);
            let saved = s.cx.save_context();
            self.include_prev.insert(n, saved);
            if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
                s.cx.switch_to_context(c);
            }
        } else {
            self.in_include.insert(n, false);
            if let Some(p) = self.include_prev.remove(&n) {
                s.cx.switch_to_saved(p);
            }
        }
    }

    fn metadata_list(&self, s: &Sema, def: NodeId) -> Vec<NodeId> {
        s.ast.metadata.get(&def).cloned().unwrap_or_default()
    }

    fn variable_definition(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::VariableDefinition { list, .. } = *s.ast.kind(n) else { return };
        // `node.list.evaluate`: the bindings' expressions have no metadata effects.
        if self.add_position {
            self.add_position_metadata(s, n, false, n);
        }
        let metas = self.metadata_list(s, n);
        if metas.is_empty() {
            return;
        }
        let bindings = match s.ast.kind(list) {
            Kind::List { items } => items.clone(),
            _ => vec![list],
        };
        for b in bindings {
            if !matches!(s.ast.kind(b), Kind::VariableBinding { .. }) {
                continue;
            }
            let Some(r) = s.nodes.get(b).and_then(|d| d.r) else { continue };
            let Some(slot) = s.cx.ref_slot(r) else { continue };
            if s.cx.s(slot).metadata.is_some() {
                continue;
            }
            for &m in &metas {
                if matches!(s.ast.kind(m), Kind::MetaData { .. }) {
                    self.add_metadata_to_slot(s, slot, m);
                }
            }
        }
    }

    fn function_definition(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::FunctionDefinition { fexpr, name, .. } = *s.ast.kind(n) else { return };
        // `fdn.fexpr.kind`: the function name's kind token (get/set/empty).
        let kind = match s.nodes.get(fexpr).and_then(|d| d.fun_kind) {
            Some(k) => k,
            None => match *s.ast.kind(name) {
                Kind::FunctionName { kind, .. } => super::abcparse::token_value(kind),
                _ => K_EMPTY,
            },
        };
        let slot = s.nodes.get(fexpr).and_then(|d| d.r).and_then(|r| s.cx.ref_slot_kind(r, kind));
        if self.add_position {
            self.add_position_metadata(s, n, false, n);
        }
        let metas = self.metadata_list(s, n);
        if let Some(slot) = slot
            && s.cx.s(slot).metadata.is_none()
            && !metas.is_empty()
        {
            for m in metas {
                if matches!(s.ast.kind(m), Kind::MetaData { .. }) {
                    self.add_metadata_to_slot(s, slot, m);
                }
            }
        }
    }

    fn class_definition(&mut self, s: &mut Sema, n: NodeId) {
        if self.doing_class {
            return;
        }
        self.doing_class = true;
        let Kind::ClassDefinition { statements, clsdefs, .. } = s.ast.kind(n).clone() else { return };
        let (cframe, iframe, instanceinits) = {
            let c = s.nodes.class(n);
            (c.cframe, c.iframe, c.instanceinits.clone())
        };
        if let Some(cf) = cframe {
            s.cx.push_static_class_scopes(cf);
        }
        if let Some(st) = statements {
            self.eval(s, st);
        }
        self.doing_class = false;
        for c in clsdefs {
            self.eval(s, c);
        }
        if let Some(i) = iframe {
            s.cx.push_scope(i);
        }
        for init in instanceinits {
            self.eval(s, init);
            if self.add_position
                && let Kind::FunctionDefinition { fexpr, .. } = *s.ast.kind(init)
                && let Some(r) = s.nodes.get(fexpr).and_then(|d| d.r)
                && s.cx.str(s.cx.refs[r.0 as usize].name) == "$construct"
            {
                self.add_position_metadata(s, init, true, n);
            }
        }
        if iframe.is_some() {
            s.cx.pop_scope();
        }
        if let Some(cf) = cframe {
            s.cx.pop_static_class_scopes(cf);
        }
        let slot = s.nodes.get(n).and_then(|d| d.r).and_then(|r| s.cx.ref_slot(r));
        if self.add_position {
            self.add_position_metadata(s, n, false, n);
        }
        let metas = self.metadata_list(s, n);
        if let Some(slot) = slot
            && s.cx.s(slot).metadata.is_none()
            && !metas.is_empty()
        {
            for m in metas {
                if matches!(s.ast.kind(m), Kind::MetaData { .. }) {
                    self.add_metadata_to_slot(s, slot, m);
                }
            }
        }
    }

    /// `addMetadataToSlot` (DocCommentNodes are never added).
    fn add_metadata_to_slot(&mut self, s: &mut Sema, slot: SlotIdx, m: NodeId) {
        if s.nodes.get(m).and_then(|d| d.metadata.as_ref()).is_none() {
            self.metadata_node(s, m);
        }
        if let Some(md) = s.nodes.get(m).and_then(|d| d.metadata.clone()) {
            s.cx.sm(slot).add_metadata(md);
        }
    }

    /// `makePositionMetadata` + `addMetaDataNode`: a metadata node for `def`'s position,
    /// added to `owner`'s metadata list (the class, for a constructor).
    fn add_position_metadata(&mut self, s: &mut Sema, def: NodeId, is_ctor: bool, owner: NodeId) {
        let id = s.cx.intern(if is_ctor { GO_TO_CTOR_DEFINITION_HELP } else { GO_TO_DEFINITION_HELP });
        let pos = s.ast.pos(def).to_string();
        let pos_key = s.cx.intern("pos");
        let pos_val = s.cx.intern(&pos);
        let mut values = Vec::new();
        if self.add_file {
            let origin = s.cx.ctxs[s.cx.cur].origin.clone();
            let file_key = s.cx.intern("file");
            let file_val = s.cx.intern(&origin);
            values.push((Some(file_key), file_val));
        }
        values.push((Some(pos_key), pos_val));
        // `cx.getNodeFactory().metaData(null, -1)`
        let node = s.nf().meta_data();
        let d = s.nodes.d(node);
        d.metadata = Some(MetaData { id, values });
        d.metadata_parsed = true;
        d.metadata_def = Some(owner);
        s.ast.metadata.entry(owner).or_default().push(node);
    }
}
