//! Port of ASC's `FlowAnalyzer`: binds names to slots, defines packages, classes, functions and
//! variables in their scopes, checks attributes and inheritance, and records the control flow
//! (through [`FlowGraph`]) that later gives reaching definitions.
//!
//! Split by topic: expressions here, statements in `stmt`, definitions in `defs`, classes in
//! `classes`, programs and packages in `program`.

use std::collections::BTreeMap;

use super::Sema;
use super::flowgraph::FlowGraph;
use super::intern::Sym;
use super::world::*;
use as3c_syntax::ast::*;
use as3c_syntax::errors::*;

mod attrs;
mod classes;
mod defs;
mod expr;
mod func;
mod program;
mod stmt;

// Evaluator.java: this_contexts values.
pub const GLOBAL_THIS: i32 = 0;
pub const INSTANCE_THIS: i32 = 1;
pub const ERROR_THIS: i32 = 2;
pub const CINIT_THIS: i32 = 3;
pub const PACKAGE_THIS: i32 = 4;
pub const INIT_THIS: i32 = 5;
// super_context values.
pub const SUPER_STATEMENT: i32 = 0;
pub const SUPER_EXPRESSION: i32 = 1;
pub const SUPER_ERROR: i32 = 2;
pub const SUPER_ERROR2: i32 = 3;
pub const SUPER_ERROR_ES4: i32 = 4;

/// FlowAnalyzer's `CaseList`.
#[derive(Debug, Default, Clone)]
pub struct CaseList {
    pub items: Vec<Option<NodeId>>,
    pub has_default: bool,
}

/// ASC `util.Multinames`: name → namespaces, with ASC's copy-on-write delegation (a `putAll`
/// into an empty map just points at the other map until either is written).
#[derive(Debug, Default, Clone)]
pub struct Multinames {
    pub map: BTreeMap<Vec<u16>, NssId>,
    pub delegate: Option<MnId>,
    pub delegate_size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MnId(pub u32);

/// Per-node FlowAnalyzer data that ASC keeps in node fields.
#[derive(Debug, Default, Clone)]
pub struct FlowNodeData {
    /// `SelectorNode.base`.
    pub selector_base: Option<ObjId>,
    /// `Node.block`.
    pub block: Option<super::flowgraph::BlockId>,
    /// `gen_bits` of set expressions and expression statements.
    pub gen_bits: Option<BitSet>,
    pub loop_index: i32,
    pub number_usage: Option<NumberUsage>,
    pub is_true: bool,
    pub is_false: bool,
    /// `activation` of with/catch nodes.
    pub activation: Option<ObjId>,
    pub void_result: bool,
    pub expected_type: Option<ObjId>,
    /// QualifiedExpressionNode.nss.
    pub qe_nss: Option<NssId>,
    /// `SetExpressionNode.is_initializer`.
    pub is_initializer: bool,
}

#[derive(Debug, Default)]
pub struct FlowAnalyzer {
    pub g: FlowGraph,
    // Emitter state.
    doing_method: bool,
    doing_class: bool,
    doing_package: bool,

    interface_methods: Option<Names>,
    define_cv: bool,
    error_node_seen: bool,
    endpoint_dominator_is_set: bool,
    found_circular_or_duplicate_class_definition: bool,
    endpoint_dominator: Option<NodeId>,
    case_exprs: Vec<CaseList>,
    fexprs_sets: Vec<Vec<NodeId>>,
    clsdefs_sets: Vec<Vec<NodeId>>,
    instanceinits_sets: Vec<Vec<NodeId>>,
    staticfexprs_sets: Vec<Vec<NodeId>>,
    usednamespaces_sets: Vec<NssId>,
    used_def_namespaces_sets: Vec<NssId>,
    importednames_sets: Vec<MnId>,
    private_namespaces: Vec<ObjId>,
    default_namespaces: Vec<ObjId>,
    public_namespaces: Vec<ObjId>,
    protected_namespaces: Vec<ObjId>,
    static_protected_namespaces: Vec<ObjId>,
    max_params_stack: Vec<i32>,
    max_locals_stack: Vec<i32>,
    max_temps_stack: Vec<i32>,
    fun_name_stack: Vec<String>,
    with_used_stack: Vec<i32>,
    exceptions_used_stack: Vec<i32>,
    number_usage_stack: Vec<NumberUsage>,
    region_name_stack: Vec<String>,
    package_name: String,
    import_context: Vec<bool>,
    strict_context: Vec<bool>,
    this_contexts: Vec<i32>,
    super_context: Vec<i32>,
    resolve_inheritance: bool,
    // Dependency sets (ASC's HashSets; only used for dependency analysis, never iterated for
    // diagnostics).
    import_def_unresolved_sets: Vec<Vec<RefId>>,
    package_unresolved_sets: Vec<Vec<RefId>>,
    ns_unresolved_sets: Vec<Vec<RefId>>,
    fa_unresolved_sets: Vec<Vec<RefId>>,
    ce_unresolved_sets: Vec<Vec<RefId>>,
    body_unresolved_sets: Vec<Vec<RefId>>,
    rt_unresolved_sets: Vec<Vec<RefId>>,
    unresolved: Vec<RefId>,
    program_node_temp: i32,
    local_file_namespace: Option<ObjId>,
    loop_index: i32,
    inside_switch: i32,
    inside_loop: i32,
    /// Multinames arena.
    pub mns: Vec<Multinames>,
    /// Node data.
    pub fnd: std::collections::HashMap<NodeId, FlowNodeData>,
    pub funs: std::collections::HashMap<NodeId, defs::FunData>,
    pub fundefs: std::collections::HashMap<NodeId, defs::FunDefData>,
    pub nsdefs: std::collections::HashMap<NodeId, defs::NsDefData>,
    pub pkgs: std::collections::HashMap<NodeId, defs::PkgData>,
    /// `VariableBindingNode.debug_name`.
    pub var_debug_names: std::collections::HashMap<NodeId, String>,
    pub cls_extra: std::collections::HashMap<NodeId, classes::ClsExtra>,
    /// `ProgramNode.used_def_namespaces`.
    pub program_used_def: std::collections::HashMap<NodeId, NssId>,
    in_include: std::collections::HashMap<NodeId, bool>,
    include_prev_cx: std::collections::HashMap<NodeId, crate::sema::cx::SavedCtx>,
    /// `SuperStatementNode.baseobj`.
    pub super_baseobj: std::collections::HashMap<NodeId, ObjId>,
    /// The scanner mark after parsing the unit (`cx.input.positionOfMark()`), used as the
    /// position of synthetic returns in default constructors.
    pub unit_mark: i32,
}

impl FlowAnalyzer {
    pub fn new() -> FlowAnalyzer {
        FlowAnalyzer { g: FlowGraph::new(), resolve_inheritance: true, import_context: vec![false], ..Default::default() }
    }

    pub fn def_attrs_pub(&self, s: &Sema, n: NodeId) -> Option<NodeId> {
        self.def_attrs(s, n)
    }

    pub fn initializer_statement_pub(&mut self, s: &mut Sema, n: NodeId) -> NodeId {
        self.initializer_statement(s, n)
    }

    pub fn class_needs_init(&self, n: NodeId) -> bool {
        self.cls_extra.get(&n).map(|c| c.needs_init).unwrap_or(false)
    }

    pub fn set_class_needs_init(&mut self, n: NodeId, v: bool) {
        if let Some(c) = self.cls_extra.get_mut(&n) {
            c.needs_init = v;
        }
    }

    pub fn class_staticfexprs(&self, n: NodeId) -> Vec<NodeId> {
        self.cls_extra.get(&n).map(|c| c.staticfexprs.clone()).unwrap_or_default()
    }

    /// `ClassDefinitionNode.clsdefs` (FlowAnalyzer's sorted list once it made one).
    pub fn class_clsdefs(&self, s: &Sema, n: NodeId) -> Vec<NodeId> {
        if let Some(c) = self.cls_extra.get(&n).and_then(|c| c.clsdefs.clone()) {
            return c;
        }
        match s.ast.kind(n) {
            Kind::ClassDefinition { clsdefs, .. } => clsdefs.clone(),
            _ => Vec::new(),
        }
    }

    pub fn fd(&mut self, n: NodeId) -> &mut FlowNodeData {
        self.fnd.entry(n).or_default()
    }

    // ---------------------------------------------------------------- Multinames

    pub fn new_mn(&mut self) -> MnId {
        self.mns.push(Multinames::default());
        MnId(self.mns.len() as u32 - 1)
    }

    pub fn mn_get(&self, m: MnId, name: &[u16]) -> Option<NssId> {
        let mm = &self.mns[m.0 as usize];
        match mm.delegate {
            Some(d) => self.mn_get(d, name),
            None => mm.map.get(name).copied(),
        }
    }

    pub fn mn_size(&self, m: MnId) -> usize {
        let mm = &self.mns[m.0 as usize];
        match mm.delegate {
            Some(d) => self.mn_size(d),
            None => mm.map.len(),
        }
    }

    pub fn mn_entries(&self, m: MnId) -> Vec<(Vec<u16>, NssId)> {
        let mm = &self.mns[m.0 as usize];
        match mm.delegate {
            Some(d) => self.mn_entries(d),
            None => mm.map.iter().map(|(k, v)| (k.clone(), *v)).collect(),
        }
    }

    /// `checkDelegate`. ASC throws when the delegate changed size since it was taken.
    fn mn_check_delegate(&mut self, s: &mut Sema, m: MnId) {
        if let Some(d) = self.mns[m.0 as usize].delegate {
            if self.mn_size(d) != self.mns[m.0 as usize].delegate_size {
                s.cx.abort = true;
                return;
            }
            let entries = self.mn_entries(d);
            let mm = &mut self.mns[m.0 as usize];
            for (k, v) in entries {
                mm.map.insert(k, v);
            }
            mm.delegate = None;
            mm.delegate_size = 0;
        }
    }

    pub fn mn_put(&mut self, s: &mut Sema, m: MnId, name: Vec<u16>, nss: NssId) {
        self.mn_check_delegate(s, m);
        self.mns[m.0 as usize].map.insert(name, nss);
    }

    pub fn mn_put_all(&mut self, s: &mut Sema, m: MnId, other: MnId) {
        if self.mn_size(m) == 0 && self.mns[m.0 as usize].delegate.is_none() {
            let size = self.mn_size(other);
            let mm = &mut self.mns[m.0 as usize];
            mm.delegate = Some(other);
            mm.delegate_size = size;
            return;
        }
        self.mn_check_delegate(s, m);
        for (k, v) in self.mn_entries(other) {
            self.mn_put(s, m, k, v);
        }
    }

    pub fn mn_clear(&mut self, m: MnId) {
        let mm = &mut self.mns[m.0 as usize];
        mm.delegate = None;
        mm.map.clear();
    }

    // ---------------------------------------------------------------- Emitter calls

    fn start_method(&mut self) {
        self.doing_method = true;
        self.g.start_method();
    }

    fn finish_method(&mut self, s: &mut Sema) {
        self.doing_method = false;
        let Sema { cx, ast, nodes, .. } = s;
        let mut node_ref = |cx: &mut super::cx::Cx, n: NodeId| -> Option<RefId> { node_get_ref(cx, ast, nodes, n) };
        self.g.finish_method(cx, &mut node_ref);
    }

    fn allocate_temp(&mut self) -> i32 {
        self.g.allocate_temp()
    }

    fn free_temp(&mut self) {
        self.g.free_temp();
    }

    /// `checkFeature`: record the current block on the node while analyzing a method.
    fn check_feature(&mut self, n: NodeId) {
        if self.doing_method {
            let b = self.g.get_block();
            let d = self.fd(n);
            if d.block.is_none() {
                d.block = Some(b);
            }
        }
    }

    // ---------------------------------------------------------------- helpers

    fn pos(&self, s: &Sema, n: NodeId) -> i32 {
        s.ast.pos(n) as i32
    }

    /// `Value.getValue(cx)`.
    fn value_of(&self, s: &mut Sema, v: Option<Value>) -> Option<Value> {
        match v {
            Some(Value::Ref(r)) => s.cx.ref_value(r),
            other => other,
        }
    }

    pub fn error(&self, s: &mut Sema, pos: i32, code: u32, args: &[&str]) {
        s.cx.error(pos, code, args);
    }

    fn internal_error_at(&self, s: &mut Sema, pos: i32, msg: &str) {
        s.cx.localized(pos, msg.to_string(), kError_InternalError, false);
    }

    fn unresolved_add(&mut self, r: RefId) {
        if !self.unresolved.contains(&r) {
            self.unresolved.push(r);
        }
    }

    /// `X_unresolved_sets.last().addAll(unresolved); unresolved.clear()`.
    fn flush_unresolved(&mut self, which: UnresolvedSet) {
        let u = std::mem::take(&mut self.unresolved);
        let set = match which {
            UnresolvedSet::Rt => &mut self.rt_unresolved_sets,
            UnresolvedSet::Ns => &mut self.ns_unresolved_sets,
            UnresolvedSet::Ce => &mut self.ce_unresolved_sets,
            UnresolvedSet::Body => &mut self.body_unresolved_sets,
            UnresolvedSet::Fa => &mut self.fa_unresolved_sets,
        };
        if let Some(last) = set.last_mut() {
            for r in u {
                if !last.contains(&r) {
                    last.push(r);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum UnresolvedSet {
    Rt,
    Ns,
    Ce,
    Body,
    Fa,
}

/// `Node.getRef(cx)` as FlowGraphEmitter uses it for definitions: set expressions and
/// namespace definitions return their `ref`; an expression statement makes a reference to
/// the global `_cv` slot the first time.
fn node_get_ref(cx: &mut super::cx::Cx, ast: &Ast, nodes: &mut super::nodes::Nodes, n: NodeId) -> Option<RefId> {
    match ast.kind(n) {
        Kind::Selector(Selector { kind: SelKind::Set { .. }, .. }) | Kind::NamespaceDefinition { .. } => nodes.r(n),
        Kind::ExpressionStatement { .. } => {
            if nodes.r(n).is_none() {
                let cv = cx.intern("_cv");
                let ins = cx.st.internal_namespace;
                let r = cx.new_ref(None, cv, Some(ins), K_GET);
                nodes.d(n).r = Some(r);
            }
            nodes.r(n)
        }
        _ => None,
    }
}
