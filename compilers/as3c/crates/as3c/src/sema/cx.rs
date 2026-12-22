//! ASC `Context` + `ContextStatics`, and the methods of the object model that need them
//! (`ObjectValue`, `TypeValue`, `TypeInfo`). One `Cx` holds everything one compile shares.

use std::collections::{HashMap, HashSet};

use super::builder::{Builder, BuilderKind};
use super::intern::{Interner, Sym};
use super::refval::RefVal;
use super::world::*;
use as3c_syntax::input::InputBuffer;

/// One diagnostic as ASC's `CompilerHandler` receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diag {
    pub origin: String,
    /// 1-based, or -1 when the context has no input (ASC reports imports that way).
    pub line: i32,
    pub col: i32,
    pub code: u32,
    pub message: String,
    pub warning: bool,
    /// The batch plug whose context reported it (not part of ASC's diagnostic: legacy 5.5's handler
    /// per plug). None outside the batch compiler.
    pub owner: Option<usize>,
}

/// The per-`Context` part (ASC creates one per unit, include and import; they share statics).
#[derive(Debug)]
pub struct CtxData {
    pub id: i32,
    pub origin: String,
    pub input: Option<InputBuffer>,
    /// Identity of `input` (ASC compares InputBuffers by identity; `switchToContext` shares them).
    pub input_id: i32,
    /// The def-types list this context uses (`Context.def_types`, shared by `switchToContext`).
    pub def_types: usize,
    /// UnresolvedNamespace → the scope chain it was created in (ASC keeps a TreeMap ordered
    /// by `ObjectValueCompare`).
    pub unresolved_namespaces: Option<usize>,
    /// `setQualifiedOrigin` (legacy 5.5's frame scripts): what `getQualifiedErrorOrigin` returns
    /// instead of the origin, used for the debug file name of functions.
    pub qualified_origin: Option<String>,
    /// The batch plug the context belongs to (see [`Diag::owner`]); carried by `switchToContext`.
    pub owner: Option<usize>,
}

/// What `new Context(statics).switchToContext(cx)` captures: enough to switch back.
#[derive(Debug, Clone)]
pub struct SavedCtx {
    origin: String,
    qualified_origin: Option<String>,
    owner: Option<usize>,
    input: Option<InputBuffer>,
    input_id: i32,
    def_types: usize,
    unresolved: Option<usize>,
}

/// The ObjectValue singletons ASC keeps in static fields.
#[derive(Debug, Clone, Copy)]
pub struct Singletons {
    pub undefined_value: ObjId,
    pub null_value: ObjId,
    pub enumerable_namespace: ObjId,
    pub label_namespace: ObjId,
    pub loop_label_namespace: ObjId,
    pub object_prototype: ObjId,
    pub internal_namespace: ObjId,
    pub intrinsic_attribute: ObjId,
    pub intrinsic_namespace: ObjId,
    pub static_attribute: ObjId,
    pub dynamic_attribute: ObjId,
    pub final_attribute: ObjId,
    pub virtual_attribute: ObjId,
    pub override_attribute: ObjId,
    pub native_attribute: ObjId,
}

#[derive(Debug, Default, Clone, Copy)]
struct TypeCache {
    public_ns: Option<ObjId>,
    as3_ns: Option<ObjId>,
    any_ns: Option<ObjId>,
    no: Option<ObjId>,
    object: Option<ObjId>,
    array: Option<ObjId>,
    void: Option<ObjId>,
    null: Option<ObjId>,
    boolean: Option<ObjId>,
    string: Option<ObjId>,
    type_: Option<ObjId>,
    function: Option<ObjId>,
    int: Option<ObjId>,
    uint: Option<ObjId>,
    number: Option<ObjId>,
    double: Option<ObjId>,
    decimal: Option<ObjId>,
    xml: Option<ObjId>,
    xml_list: Option<ObjId>,
    regexp: Option<ObjId>,
    vector: Option<ObjId>,
    vector_obj: Option<ObjId>,
    boolean_true: Option<ObjId>,
    boolean_false: Option<ObjId>,
}

#[derive(Debug)]
pub struct Cx {
    pub strs: Interner,
    pub objs: Vec<Obj>,
    pub slots: Vec<Slot>,
    pub tis: Vec<TypeInfo>,
    pub refs: Vec<RefVal>,
    pub buis: Vec<Builder>,
    pub nss: Vec<Vec<ObjId>>,
    /// NamespacesTable: content when interned → lists (ASC's HashMap keyed by mutable lists).
    nss_intern: HashMap<Vec<ObjId>, Vec<NssId>>,

    // ---- ContextStatics
    pub scopes: Vec<ObjId>,
    pub versions: Vec<i32>,
    pub with_depth: i32,
    pub global: Option<ObjId>,
    pub builtins: HashMap<Sym, ObjId>,
    pub user_defined: HashMap<Sym, ObjId>,
    ns_maps: [HashMap<Sym, ObjId>; 5],
    pub valid_imports: HashSet<Sym>,
    pub global_prototype: Option<ObjId>,
    next_slot_id: i32,
    expected_slot_id: i32,
    pub unresolved_ns_count: i32,
    pub ticket_count: i32,
    pub use_static_semantics: bool,
    pub dialect: i32,
    pub check_version: bool,
    pub use_namespaces: Vec<Sym>,
    pub abc_version: i32,
    pub es4_numerics: bool,
    pub es4_nullability: bool,
    pub es4_vectors: bool,
    cache: TypeCache,
    pub err_count: i32,
    pub diags: Vec<Diag>,
    pub st: Singletons,
    /// `ActionBlockEmitter.global_method_names` (method ids for global functions), one list per
    /// emitter. ASC keeps the current emitter in the statics (`cx.setEmitter`); `emitter` is its
    /// index. A single-unit compile uses emitter 0 only.
    pub emitter_method_names: Vec<Vec<Sym>>,
    pub emitter: usize,
    /// AbcParser's shared function object (`dummyFunc`).
    pub dummy_func: Option<ObjId>,

    // ---- Context
    pub ctxs: Vec<CtxData>,
    /// The owner new contexts get ([`CtxData::owner`]); the batch compiler sets it per plug.
    pub new_owner: Option<usize>,
    pub cur: usize,
    /// `Context.def_types` lists (contexts share them after `switchToContext`).
    pub def_type_lists: Vec<Vec<Option<TiId>>>,
    /// `Context.unresolved_namespaces` maps (shared the same way): UnresolvedNamespace → the
    /// scope chain it was created in, ordered by `ObjectValueCompare`.
    pub unresolved_maps: Vec<Vec<(ObjId, Vec<ObjId>)>>,
    next_context_id: i32,
    /// ASC threw an exception here (a null dereference or bad cast in its own code). The
    /// passes unwind and the compile ends, as the exception would.
    pub abort: bool,
}

impl Cx {
    pub fn new() -> Cx {
        let mut cx = Cx {
            strs: Interner::default(),
            objs: Vec::new(),
            slots: Vec::new(),
            tis: Vec::new(),
            refs: Vec::new(),
            buis: Vec::new(),
            nss: Vec::new(),
            nss_intern: HashMap::new(),
            scopes: Vec::new(),
            versions: Vec::new(),
            with_depth: -1,
            global: None,
            builtins: HashMap::new(),
            user_defined: HashMap::new(),
            ns_maps: Default::default(),
            valid_imports: HashSet::new(),
            global_prototype: None,
            next_slot_id: 1,
            expected_slot_id: -1,
            unresolved_ns_count: 0,
            ticket_count: 0,
            use_static_semantics: false,
            dialect: 9,
            check_version: false,
            use_namespaces: Vec::new(),
            abc_version: 1,
            es4_numerics: false,
            es4_nullability: false,
            es4_vectors: true,
            cache: TypeCache::default(),
            err_count: 0,
            diags: Vec::new(),
            st: Singletons {
                undefined_value: ObjId(0),
                null_value: ObjId(0),
                enumerable_namespace: ObjId(0),
                label_namespace: ObjId(0),
                loop_label_namespace: ObjId(0),
                object_prototype: ObjId(0),
                internal_namespace: ObjId(0),
                intrinsic_attribute: ObjId(0),
                intrinsic_namespace: ObjId(0),
                static_attribute: ObjId(0),
                dynamic_attribute: ObjId(0),
                final_attribute: ObjId(0),
                virtual_attribute: ObjId(0),
                override_attribute: ObjId(0),
                native_attribute: ObjId(0),
            },
            emitter_method_names: vec![Vec::new()],
            emitter: 0,
            dummy_func: None,
            ctxs: Vec::new(),
            new_owner: None,
            cur: 0,
            def_type_lists: Vec::new(),
            unresolved_maps: Vec::new(),
            next_context_id: 0,
            abort: false,
        };
        // ObjectValue.init()
        let plain = |cx: &mut Cx| cx.alloc_obj(Obj::plain());
        cx.st.undefined_value = plain(&mut cx);
        cx.st.null_value = plain(&mut cx);
        cx.st.enumerable_namespace = plain(&mut cx);
        let label = cx.strs.intern("label namespace");
        cx.st.label_namespace = cx.new_namespace_value(NS_PRIVATE);
        cx.objs[cx.st.label_namespace.0 as usize].name = label;
        let loop_label = cx.strs.intern("loop label namespace name");
        cx.st.loop_label_namespace = cx.new_namespace_value(NS_PRIVATE);
        cx.objs[cx.st.loop_label_namespace.0 as usize].name = loop_label;
        cx.st.object_prototype = plain(&mut cx);
        cx.st.internal_namespace = plain(&mut cx);
        cx.st.intrinsic_attribute = plain(&mut cx);
        cx.st.intrinsic_namespace = plain(&mut cx);
        cx.st.static_attribute = plain(&mut cx);
        cx.st.dynamic_attribute = plain(&mut cx);
        cx.st.final_attribute = plain(&mut cx);
        cx.st.virtual_attribute = plain(&mut cx);
        cx.st.override_attribute = plain(&mut cx);
        cx.st.native_attribute = plain(&mut cx);
        cx
    }

    /// A new emitter (`new ActionBlockEmitter(...)`); it does not become current.
    pub fn new_emitter(&mut self) -> usize {
        self.emitter_method_names.push(Vec::new());
        self.emitter_method_names.len() - 1
    }

    /// ASC `new Context(statics)`: a new context sharing this compile's statics. Returns its
    /// index; it does not become current.
    pub fn new_context(&mut self, origin: &str, input: Option<InputBuffer>) -> usize {
        let id = self.next_context_id;
        self.next_context_id += 1;
        self.def_type_lists.push(Vec::new());
        let def_types = self.def_type_lists.len() - 1;
        self.ctxs.push(CtxData {
            id,
            origin: origin.to_string(),
            input,
            input_id: id,
            def_types,
            unresolved_namespaces: None,
            qualified_origin: None,
            owner: self.new_owner,
        });
        self.ctxs.len() - 1
    }

    /// `prev = new Context(statics); prev.switchToContext(cx)`.
    pub fn save_context(&self) -> SavedCtx {
        let c = &self.ctxs[self.cur];
        SavedCtx {
            origin: c.origin.clone(),
            qualified_origin: c.qualified_origin.clone(),
            owner: c.owner,
            input: c.input.clone(),
            input_id: c.input_id,
            def_types: c.def_types,
            unresolved: c.unresolved_namespaces,
        }
    }

    fn merge_unresolved(&mut self, other: Option<usize>) {
        let Some(o) = other else { return };
        let cur = self.cur;
        match self.ctxs[cur].unresolved_namespaces {
            None => self.ctxs[cur].unresolved_namespaces = Some(o),
            Some(m) if m == o => {}
            Some(m) => {
                for (ns, scopes) in self.unresolved_maps[o].clone() {
                    let pos = self.unresolved_maps[m].binary_search_by(|(k, _)| self.ov_compare(*k, ns));
                    if let Err(p) = pos {
                        self.unresolved_maps[m].insert(p, (ns, scopes));
                    }
                }
            }
        }
    }

    /// `cx.switchToContext(ctxs[other])`: the current context takes the other's input and
    /// origin, and shares its def types and unresolved namespaces.
    pub fn switch_to_context(&mut self, other: usize) {
        let (origin, qualified, owner, input, iid, dt, un) = {
            let o = &self.ctxs[other];
            (o.origin.clone(), o.qualified_origin.clone(), o.owner, o.input.clone(), o.input_id, o.def_types, o.unresolved_namespaces)
        };
        self.merge_unresolved(un);
        let c = &mut self.ctxs[self.cur];
        c.origin = origin;
        c.qualified_origin = qualified;
        c.owner = owner;
        c.input = input;
        c.input_id = iid;
        c.def_types = dt;
    }

    /// `cx.switchToContext(prev)` with a saved context.
    pub fn switch_to_saved(&mut self, saved: SavedCtx) {
        self.merge_unresolved(saved.unresolved);
        let c = &mut self.ctxs[self.cur];
        c.origin = saved.origin;
        c.qualified_origin = saved.qualified_origin;
        c.owner = saved.owner;
        c.input = saved.input;
        c.input_id = saved.input_id;
        c.def_types = saved.def_types;
    }

    pub fn context_id(&self) -> i32 {
        self.ctxs.get(self.cur).map(|c| c.id).unwrap_or(-1)
    }

    // ---- arena access

    pub fn alloc_obj(&mut self, o: Obj) -> ObjId {
        self.objs.push(o);
        ObjId(self.objs.len() as u32 - 1)
    }

    pub fn o(&self, id: ObjId) -> &Obj {
        &self.objs[id.0 as usize]
    }

    pub fn om(&mut self, id: ObjId) -> &mut Obj {
        &mut self.objs[id.0 as usize]
    }

    pub fn s(&self, id: SlotIdx) -> &Slot {
        &self.slots[id.0 as usize]
    }

    pub fn sm(&mut self, id: SlotIdx) -> &mut Slot {
        &mut self.slots[id.0 as usize]
    }

    pub fn ti(&self, id: TiId) -> &TypeInfo {
        &self.tis[id.0 as usize]
    }

    pub fn tim(&mut self, id: TiId) -> &mut TypeInfo {
        &mut self.tis[id.0 as usize]
    }

    pub fn b(&self, id: BuiId) -> &Builder {
        &self.buis[id.0 as usize]
    }

    pub fn bm(&mut self, id: BuiId) -> &mut Builder {
        &mut self.buis[id.0 as usize]
    }

    pub fn r(&self, id: RefId) -> &RefVal {
        &self.refs[id.0 as usize]
    }

    pub fn rm(&mut self, id: RefId) -> &mut RefVal {
        &mut self.refs[id.0 as usize]
    }

    pub fn td(&self, id: ObjId) -> &TypeData {
        self.o(id).td().expect("not a TypeValue")
    }

    pub fn tdm(&mut self, id: ObjId) -> &mut TypeData {
        self.om(id).td_mut().expect("not a TypeValue")
    }

    /// `Slot.getObjectValue()`: the value cast to ObjectValue. A ReferenceValue there makes
    /// ASC throw ClassCastException.
    pub fn slot_object_value(&mut self, s: SlotIdx) -> Option<ObjId> {
        match self.s(s).value() {
            Some(Value::Obj(o)) => Some(o),
            Some(Value::Ref(_)) => {
                self.abort = true;
                None
            }
            None => None,
        }
    }

    pub fn is_type(&self, id: ObjId) -> bool {
        self.o(id).is_type()
    }

    /// `Slot.getInitializerValue()`: the stored value regardless of const-ness, cast to
    /// ObjectValue (a ReferenceValue there makes ASC throw).
    pub fn slot_initializer_value(&mut self, s: SlotIdx) -> Option<ObjId> {
        match self.s(s).raw_value() {
            Some(Value::Obj(o)) => Some(o),
            Some(Value::Ref(_)) => {
                self.abort = true;
                None
            }
            None => None,
        }
    }

    pub fn intern(&mut self, s: &str) -> Sym {
        self.strs.intern(s)
    }

    pub fn str(&self, s: Sym) -> String {
        self.strs.string(s)
    }

    pub fn name_of(&self, o: ObjId) -> Sym {
        self.o(o).name
    }

    // ---- Namespaces lists

    pub fn new_nss(&mut self, v: Vec<ObjId>) -> NssId {
        self.nss.push(v);
        NssId(self.nss.len() as u32 - 1)
    }

    pub fn nsl(&self, id: NssId) -> &[ObjId] {
        &self.nss[id.0 as usize]
    }

    pub fn nsl_mut(&mut self, id: NssId) -> &mut Vec<ObjId> {
        &mut self.nss[id.0 as usize]
    }

    /// `NamespacesTable.intern(Namespaces)`: an existing list whose content was and still is
    /// equal, otherwise this list itself.
    pub fn intern_nss(&mut self, list: NssId) -> NssId {
        let content = self.nsl(list).to_vec();
        if let Some(cands) = self.nss_intern.get(&content) {
            for &c in cands {
                if self.nsl(c) == content.as_slice() {
                    return c;
                }
            }
        }
        self.nss_intern.entry(content).or_default().push(list);
        list
    }

    /// `NamespacesTable.intern(ObjectValue)`.
    pub fn intern_ns1(&mut self, ns: Option<ObjId>) -> NssId {
        // ASC puts a null qualifier into the list too.
        let content: Vec<ObjId> = ns.into_iter().collect();
        if let Some(cands) = self.nss_intern.get(&content) {
            for &c in cands {
                if self.nsl(c) == content.as_slice() {
                    return c;
                }
            }
        }
        let id = self.new_nss(content.clone());
        self.nss_intern.entry(content).or_default().push(id);
        id
    }

    /// Interns a list given by value (a fresh `Namespaces` object in ASC).
    pub fn intern_nss_vec(&mut self, v: Vec<ObjId>) -> NssId {
        if let Some(cands) = self.nss_intern.get(&v) {
            for &c in cands {
                if self.nsl(c) == v.as_slice() {
                    return c;
                }
            }
        }
        let id = self.new_nss(v.clone());
        self.nss_intern.entry(v).or_default().push(id);
        id
    }

    // ---- slot ids

    pub fn get_next_slot_id(&mut self) -> i32 {
        if self.expected_slot_id != -1 {
            let id = self.expected_slot_id;
            self.expected_slot_id = -1;
            id
        } else {
            let id = self.next_slot_id;
            self.next_slot_id += 1;
            id
        }
    }

    pub fn push_expected_slot_id(&mut self, id: i32) {
        self.expected_slot_id = id;
    }

    // ---- errors

    /// ASC `Context.error(pos, code, args...)`.
    pub fn error(&mut self, pos: i32, code: u32, args: &[&str]) {
        let template = as3c_syntax::errors::message(code).unwrap_or("");
        let msg = as3c_syntax::diag::format_message(template, args);
        self.localized(pos, msg, code, false);
    }

    pub fn localized(&mut self, pos: i32, message: String, code: u32, warning: bool) {
        let pos = pos.max(0);
        let cur = self.cur;
        let (origin, line, col, owner) = match self.ctxs.get_mut(cur) {
            Some(c) => match &mut c.input {
                Some(inp) => (c.origin.clone(), inp.line(pos) as i32, inp.col(pos) as i32, c.owner),
                None => (c.origin.clone(), -1, -1, c.owner),
            },
            None => (String::new(), -1, -1, None),
        };
        self.diags.push(Diag { origin, line, col, code, message, warning, owner });
        if !warning {
            self.err_count += 1;
        }
    }

    /// ASC `internalError(msg)` (reported at position 0, code kError_InternalError).
    pub fn internal_error(&mut self, msg: &str) {
        self.localized(-1, msg.to_string(), as3c_syntax::errors::kError_InternalError, false);
    }

    pub fn error_count(&self) -> i32 {
        self.err_count
    }

    // ---- scopes

    pub fn push_scope(&mut self, scope: ObjId) {
        if self.scopes.is_empty() {
            self.global = Some(scope);
        }
        self.scopes.push(scope);
    }

    pub fn pop_scope(&mut self) {
        self.scopes.pop();
        if self.scopes.is_empty() {
            self.global = None;
        }
    }

    pub fn scope(&self) -> ObjId {
        match self.scopes.last() {
            Some(&s) => s,
            None => self.global.expect("no global scope"),
        }
    }

    /// `getScopeDepth()`.
    pub fn scope_depth(&self) -> i32 {
        self.scopes.len() as i32
    }

    pub fn scope_at(&self, n: i32) -> Option<ObjId> {
        if n >= 0 && (n as usize) < self.scopes.len() { Some(self.scopes[n as usize]) } else { self.global }
    }

    pub fn global_scope(&self) -> Option<ObjId> {
        self.global
    }

    pub fn builtin_scope(&self) -> Option<ObjId> {
        self.global_prototype
    }

    pub fn push_static_class_scopes(&mut self, cframe: ObjId) {
        if let Some(b) = self.td(cframe).baseclass {
            self.push_static_class_scopes(b);
        }
        self.push_scope(cframe);
    }

    pub fn pop_static_class_scopes(&mut self, cframe: ObjId) {
        let mut c = Some(cframe);
        while let Some(f) = c {
            self.pop_scope();
            c = self.td(f).baseclass;
        }
    }

    // ---- namespaces

    /// `Context.stripVersion`: drop an API version mark (U+E000..U+F8FF) at the end.
    pub fn strip_version(&mut self, uri: Sym) -> Sym {
        let s = self.strs.get(uri);
        if let Some(&last) = s.last() {
            // codePointAt(length-1) is the unit itself for a BMP char or a lone surrogate.
            if (0xE000..=0xF8FF).contains(&last) {
                let v = s[..s.len() - 1].to_vec();
                return self.strs.intern16(&v);
            }
        }
        uri
    }

    pub fn new_namespace_value(&mut self, ns_kind: u8) -> ObjId {
        let mut o = Obj::plain();
        o.kind = ObjKind::Namespace(NsData { ns_kind, config_ns: false, unresolved: None });
        self.alloc_obj(o)
    }

    /// `ContextStatics.getNamespace(name, kind)`.
    pub fn get_namespace(&mut self, name: Sym, ns_kind: u8) -> ObjId {
        let name = self.strip_version(name);
        let map = match ns_kind {
            NS_INTERNAL => 1,
            NS_PRIVATE => 2,
            NS_PROTECTED => 3,
            NS_STATIC_PROTECTED => 4,
            _ => 0,
        };
        if let Some(&v) = self.ns_maps[map].get(&name) {
            return v;
        }
        let v = self.new_namespace_value(ns_kind);
        self.om(v).set_value(name);
        self.om(v).name = name;
        self.ns_maps[map].insert(name, v);
        v
    }

    pub fn get_namespace_str(&mut self, name: &str, ns_kind: u8) -> ObjId {
        let s = self.intern(name);
        self.get_namespace(s, ns_kind)
    }

    pub fn remove_namespace(&mut self, name: Sym) {
        for m in self.ns_maps.iter_mut() {
            m.remove(&name);
        }
    }

    pub fn is_namespace_name(&self, name: Sym) -> bool {
        self.ns_maps[0].contains_key(&name)
    }

    /// `Context.isNamespace(ObjectValue)`.
    pub fn is_namespace(&self, obj: Option<ObjId>) -> bool {
        let Some(o) = obj else { return false };
        let ov = self.o(o);
        if ov.is_private() && self.ns_maps[2].contains_key(&ov.name) {
            true
        } else if ov.is_protected() && self.ns_maps[3].contains_key(&ov.name) {
            true
        } else if ov.is_internal() && self.ns_maps[1].contains_key(&ov.name) {
            true
        } else {
            self.ns_maps[0].contains_key(&ov.name)
        }
    }

    pub fn public_namespace(&mut self) -> ObjId {
        if let Some(n) = self.cache.public_ns {
            return n;
        }
        let n = self.get_namespace(Sym::EMPTY, NS_PUBLIC);
        self.cache.public_ns = Some(n);
        n
    }

    pub fn as3_namespace(&mut self) -> ObjId {
        if let Some(n) = self.cache.as3_ns {
            return n;
        }
        let n = self.get_namespace(Sym::EMPTY, NS_PUBLIC);
        self.cache.as3_ns = Some(n);
        n
    }

    pub fn any_namespace(&mut self) -> ObjId {
        if let Some(n) = self.cache.any_ns {
            return n;
        }
        let star = self.intern("*");
        let n = self.get_namespace(star, NS_PUBLIC);
        self.cache.any_ns = Some(n);
        n
    }

    pub fn get_unique_namespace_name(&mut self, base: &str) -> Sym {
        let s = format!("{}${}", base, self.ticket_count);
        self.ticket_count += 1;
        self.intern(&s)
    }

    pub fn get_file_internal_namespace_name(&mut self) -> Sym {
        let base = self.ctxs.get(self.cur).map(|c| c.origin.clone()).unwrap_or_default();
        let base = match base.rfind(std::path::MAIN_SEPARATOR) {
            Some(i) => base[i + 1..].to_string(),
            None => base,
        };
        self.get_unique_namespace_name(&base)
    }

    // ---- QName

    /// `QName.toString()`.
    pub fn qname_sym(&mut self, q: &QName) -> Sym {
        let namepart = match &q.params {
            None => q.name,
            Some(params) => {
                // ParameterizedName.getNamePart: name + ".<" + params (no separator) + ">"
                let mut v = self.strs.get(q.name).to_vec();
                v.extend(".<".encode_utf16());
                for p in params {
                    let ps = self.qname_sym(p);
                    v.extend_from_slice(self.strs.get(ps));
                }
                v.push('>' as u16);
                self.strs.intern16(&v)
            }
        };
        match q.ns {
            Some(ns) if !self.strs.get(self.o(ns).name).is_empty() => {
                let colon = self.intern(":");
                let n = self.o(ns).name;
                self.strs.concat(&[n, colon, namepart])
            }
            _ => namepart,
        }
    }

    pub fn qname_string(&mut self, q: &QName) -> String {
        let s = self.qname_sym(q);
        self.str(s)
    }

    /// `ParameterizedName.getNamePart`.
    pub fn qname_name_part(&mut self, q: &QName) -> Sym {
        let mut q2 = q.clone();
        q2.ns = None;
        self.qname_sym(&q2)
    }

    /// `Context.computeQualifiedName`.
    pub fn compute_qualified_name(&mut self, region_part: Sym, name: Sym, qualifier: ObjId, kind: i32) -> QName {
        let kind_part = match kind {
            K_GET => "/get",
            K_SET => "/set",
            _ => "",
        };
        let ns_part = self.o(qualifier).name;
        let ns_kind = self.o(qualifier).ns_kind();
        let ns_name = if !self.strs.get(region_part).is_empty() { self.strs.concat(&[region_part, ns_part]) } else { ns_part };
        let ns = self.get_namespace(ns_name, ns_kind);
        let name = if kind_part.is_empty() {
            name
        } else {
            let k = self.intern(kind_part);
            self.strs.concat(&[name, k])
        };
        QName::new(ns, name)
    }

    /// `Context.debugName`.
    pub fn debug_name(&self, region_part: &str, name: &str, namespace_ids: Option<&[String]>, kind: i32) -> String {
        let kind_part = match kind {
            K_GET => "/get",
            K_SET => "/set",
            _ => "",
        };
        let mut out = String::from(region_part);
        let mut region_len = region_part.encode_utf16().count();
        if region_len > 0 {
            out.push('/');
            region_len += 1;
        }
        if let Some(ids) = namespace_ids {
            let last = ids.len() as i32 - 1;
            let mut n = last;
            while n >= 0 {
                let id = &ids[n as usize];
                if id.is_empty() || n == last {
                } else {
                    out.push('|');
                }
                out.push_str(id);
                n -= 1;
            }
        }
        if out.encode_utf16().count() as i64 - region_len as i64 > 0 {
            out.push(':');
        }
        out.push_str(name);
        out.push_str(kind_part);
        out
    }

    // ---- builtin types

    pub fn is_builtin(&self, name: Sym) -> bool {
        self.builtins.contains_key(&name)
    }

    pub fn builtin(&self, name: Sym) -> Option<ObjId> {
        self.builtins.get(&name).copied()
    }

    pub fn user_defined(&self, name: Sym) -> Option<ObjId> {
        self.user_defined.get(&name).copied()
    }

    pub fn set_user_defined(&mut self, name: Sym, t: ObjId) {
        self.user_defined.insert(name, t);
    }

    /// The common body of ASC's `Context.xxxType()` getters.
    fn make_builtin_type(&mut self, ns: ObjId, name: &str, type_id: i32, key_full: bool) -> ObjId {
        let n = self.intern(name);
        let qname = QName::new(ns, n);
        let full = self.qname_sym(&qname);
        let prot = self.get_namespace(full, NS_PROTECTED);
        let sprot = self.get_namespace(full, NS_STATIC_PROTECTED);
        let cb = self.new_builder(BuilderKind::class(prot, sprot), Some(qname.clone()));
        let t = self.new_type_value(cb, qname.clone(), type_id);
        let ib = self.new_builder(BuilderKind::instance(), Some(qname));
        let proto = self.new_obj_built(ib, Some(t));
        self.tdm(t).prototype = Some(proto);
        let key = if key_full { full } else { n };
        self.builtins.insert(key, t);
        t
    }

    pub fn no_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.no {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "*", TYPE_NONE, false);
        self.cache.no = Some(t);
        let proto = self.td(t).prototype.unwrap();
        let b = self.o(proto).builder.unwrap();
        self.bm(b).is_dynamic = true;
        t
    }

    pub fn object_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.object {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "Object", TYPE_OBJECT, false);
        self.cache.object = Some(t);
        t
    }

    pub fn array_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.array {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "Array", TYPE_ARRAY, false);
        self.cache.array = Some(t);
        t
    }

    pub fn void_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.void {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "void", TYPE_VOID, false);
        self.cache.void = Some(t);
        let proto = self.td(t).prototype.unwrap();
        let u = self.intern("undefined");
        self.om(proto).set_value(u);
        t
    }

    pub fn null_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.null {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "Null", TYPE_NULL, false);
        self.cache.null = Some(t);
        let proto = self.td(t).prototype.unwrap();
        let u = self.intern("null");
        self.om(proto).set_value(u);
        t
    }

    pub fn boolean_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.boolean {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "Boolean", TYPE_BOOLEAN, false);
        self.cache.boolean = Some(t);
        t
    }

    pub fn string_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.string {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "String", TYPE_STRING, false);
        self.cache.string = Some(t);
        t
    }

    pub fn type_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.type_ {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "Class", TYPE_TYPE, false);
        self.cache.type_ = Some(t);
        t
    }

    pub fn function_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.function {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "Function", TYPE_FUNCTION, false);
        self.cache.function = Some(t);
        t
    }

    pub fn int_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.int {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "int", TYPE_INT, false);
        self.cache.int = Some(t);
        t
    }

    pub fn uint_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.uint {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "uint", TYPE_UINT, false);
        self.cache.uint = Some(t);
        t
    }

    pub fn number_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.number {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "Number", TYPE_DOUBLE, false);
        self.cache.number = Some(t);
        t
    }

    pub fn double_type(&mut self) -> ObjId {
        if !self.es4_numerics {
            return self.number_type();
        }
        if let Some(t) = self.cache.double {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "double", TYPE_DOUBLE, false);
        self.cache.double = Some(t);
        let o = self.object_type();
        self.tdm(t).baseclass = Some(o);
        t
    }

    pub fn decimal_type(&mut self) -> Option<ObjId> {
        if self.cache.decimal.is_none() && self.es4_numerics {
            let pns = self.public_namespace();
            let t = self.make_builtin_type(pns, "decimal", TYPE_DECIMAL, false);
            self.cache.decimal = Some(t);
        }
        self.cache.decimal
    }

    pub fn xml_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.xml {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "XML", TYPE_XML, false);
        self.cache.xml = Some(t);
        t
    }

    pub fn regexp_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.regexp {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "RegExp", TYPE_OBJECT, false);
        self.cache.regexp = Some(t);
        t
    }

    pub fn xml_list_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.xml_list {
            return t;
        }
        let pns = self.public_namespace();
        let t = self.make_builtin_type(pns, "XMLList", TYPE_XML, false);
        self.cache.xml_list = Some(t);
        t
    }

    pub fn vector_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.vector {
            return t;
        }
        let ns = self.get_namespace_str("__AS3__.vec", NS_PUBLIC);
        let t = self.make_builtin_type(ns, "Vector", TYPE_OBJECT, true);
        self.cache.vector = Some(t);
        self.tdm(t).is_parameterized = true;
        t
    }

    pub fn vector_obj_type(&mut self) -> ObjId {
        if let Some(t) = self.cache.vector_obj {
            return t;
        }
        let ns = self.get_namespace_str("__AS3__.vec", NS_INTERNAL);
        let t = self.make_builtin_type(ns, "Vector$object", TYPE_OBJECT, true);
        self.cache.vector_obj = Some(t);
        t
    }

    pub fn boolean_true(&mut self) -> ObjId {
        if let Some(t) = self.cache.boolean_true {
            return t;
        }
        let bt = self.boolean_type();
        let v = self.intern("true");
        let o = self.new_obj_value(v, Some(bt));
        self.cache.boolean_true = Some(o);
        o
    }

    pub fn boolean_false(&mut self) -> ObjId {
        if let Some(t) = self.cache.boolean_false {
            return t;
        }
        let bt = self.boolean_type();
        let v = self.intern("false");
        let o = self.new_obj_value(v, Some(bt));
        self.cache.boolean_false = Some(o);
        o
    }

    /// Cached type getters without creating (for checks like `type == cx.decimalType()` when
    /// the type was never made).
    pub fn decimal_type_cached(&self) -> Option<ObjId> {
        self.cache.decimal
    }

    pub fn use_static_semantics(&self) -> bool {
        self.use_static_semantics
    }

    pub fn dialect_is(&self, n: i32) -> bool {
        self.dialect == n
    }

    pub fn abc_version_at_least(&self, n: i32) -> bool {
        self.abc_version >= n
    }

    pub fn version(&self) -> i32 {
        self.versions.last().copied().unwrap_or(0)
    }

    pub fn push_version(&mut self, v: i32) {
        if self.check_version {
            self.versions.push(v);
        }
    }

    pub fn pop_version(&mut self) -> i32 {
        if self.check_version { self.versions.pop().unwrap_or(0) } else { 0 }
    }

    pub fn is_valid_import(&self, name: Sym) -> bool {
        self.valid_imports.contains(&name)
    }

    pub fn add_valid_import(&mut self, name: Sym) {
        self.valid_imports.insert(name);
    }

    // ---- def types (Context.setDefType / getDefType)

    pub fn set_def_type(&mut self, def: &Option<BitSet>, ty: TiId) {
        if BitSet::is_empty(def) {
            return;
        }
        let i = BitSet::next_set_bit(def, 0).unwrap();
        let dti = self.ctxs[self.cur].def_types;
        let dt = &mut self.def_type_lists[dti];
        if i >= dt.len() {
            dt.resize(i + 1, None);
            dt[i] = Some(ty);
        } else if dt[i].is_none() {
            dt[i] = Some(ty);
        } else if dt[i] != Some(ty) {
            dt[i] = Some(ty);
        }
    }

    /// `Context.getDefType`: the combined type of the reaching definitions. `None` where ASC
    /// returns null (a reaching definition without a recorded type).
    pub fn get_def_type(&mut self, def: &Option<BitSet>) -> Option<TiId> {
        let vt = self.void_type();
        let mut ty = Some(self.default_type_info(vt));
        if BitSet::is_empty(def) {
            let nt = self.no_type();
            return Some(self.default_type_info(nt));
        }
        let bits = def.clone();
        let mut i = BitSet::next_set_bit(&bits, 0);
        while let Some(ix) = i {
            let dtl = self.ctxs[self.cur].def_types;
            let len = self.def_type_lists[dtl].len();
            if ix >= len {
                let nt = self.no_type();
                return Some(self.default_type_info(nt));
            }
            let dti = self.def_type_lists[dtl][ix];
            if ty.is_some() && self.ti(ty.unwrap()).ty == Some(vt) {
                ty = dti;
            } else if dti.is_none() {
            } else if let Some(t) = ty
                && (self.ti_type_id(t) & self.ti_type_id(dti.unwrap())) == 0
            {
                let nt = self.no_type();
                ty = Some(self.default_type_info(nt));
            }
            i = BitSet::next_set_bit(&bits, ix + 1);
        }
        ty
    }

    // ================================================================ ObjectValue

    /// `new ObjectValue(String value, TypeValue type)`.
    pub fn new_obj_value(&mut self, value: Sym, ty: Option<ObjId>) -> ObjId {
        let mut o = Obj::plain();
        o.set_value(value);
        o.ty = ty.map(|t| self.default_type_info(t));
        self.alloc_obj(o)
    }

    /// `new ObjectValue(String value, TypeInfo type)`.
    pub fn new_obj_value_ti(&mut self, value: Sym, ty: TiId) -> ObjId {
        let mut o = Obj::plain();
        o.set_value(value);
        o.ty = Some(ty);
        self.alloc_obj(o)
    }

    /// `new ObjectValue(TypeValue type)`.
    pub fn new_obj_typed(&mut self, ty: Option<ObjId>) -> ObjId {
        let mut o = Obj::plain();
        o.ty = ty.map(|t| self.default_type_info(t));
        self.alloc_obj(o)
    }

    /// `new ObjectValue(cx, builder, type)`.
    pub fn new_obj_built(&mut self, builder: BuiId, ty: Option<ObjId>) -> ObjId {
        let id = self.alloc_obj(Obj::plain());
        self.clear_instance(id, builder, ty, Sym::EMPTY);
        id
    }

    /// `ObjectValue.clearInstance(cx, builder, type, name, false)`.
    /// `clearInstance(..., save_slot_ids = true)`: the slots' ids are handed out again to the
    /// slots the object gets next (FlowAnalyzer, when a class is defined a second time).
    pub fn clear_instance_saving_slot_ids(&mut self, id: ObjId, builder: BuiId, ty: Option<ObjId>, name: Sym) {
        if !self.o(id).slots.is_empty() {
            let ids: Vec<i32> = self.o(id).slots.iter().map(|&si| self.s(si).id).collect();
            self.om(id).slot_ids = Some(crate::sema::world::SlotIdCache::new(&ids));
        }
        self.clear_instance(id, builder, ty, name);
    }

    pub fn clear_instance(&mut self, id: ObjId, builder: BuiId, ty: Option<ObjId>, name: Sym) {
        let ti = ty.map(|t| self.default_type_info(t));
        {
            let o = self.om(id);
            o.flags = 0;
            o.value = Sym::EMPTY;
            o.names = None;
            o.slots = Vec::new();
            o.deferred_class_map = Vec::new();
            o.base_objs = Vec::new();
            o.protected_ns = None;
            o.base_protected_ns = None;
            o.builder = Some(builder);
            o.ty = ti;
            o.proto = None;
            o.var_count = 0;
            o.number_usage = None;
            o.activation = None;
            o.method_info = -1;
        }
        self.builder_build(builder, id);
        self.om(id).name = name;
    }

    /// The object whose name table and lookups this object uses (`ObjectValueWrapper`).
    pub fn lookup_target(&self, id: ObjId) -> ObjId {
        match self.o(id).kind {
            ObjKind::Wrapper(w) => w,
            _ => id,
        }
    }

    pub fn remove_name(&mut self, id: ObjId, kind: i32, name: Sym, qualifier: ObjId) {
        let id = self.lookup_target(id);
        if self.o(id).names.is_some() {
            self.names_put(id, name, qualifier, names_type_from_kind(kind), -1);
        }
    }

    /// Names.find(name, namespace, type) on `id`'s table.
    fn names_find(&self, id: ObjId, name: Sym, ns: ObjId, ty: u8) -> Option<usize> {
        let id = self.lookup_target(id);
        let names = self.o(id).names.as_ref()?;
        let ns_name = self.o(ns).name;
        let ns_kind = self.o(ns).ns_kind();
        names.bucket(name, ty).find(|&i| {
            let e = &names.entries[i];
            let en = self.o(e.ns);
            en.name == ns_name && en.ns_kind() == ns_kind
        })
    }

    /// Names.containsKey(name, namespace, type).
    pub fn names_contains(&self, id: ObjId, name: Sym, ns: ObjId, ty: u8) -> bool {
        let id = self.lookup_target(id);
        match self.names_find(id, name, ns, ty) {
            Some(i) => self.o(id).names.as_ref().unwrap().entries[i].slot != -1,
            None => false,
        }
    }

    /// Names.get(name, namespace, type).
    fn names_get(&self, id: ObjId, name: Sym, ns: ObjId, ty: u8) -> i32 {
        let id = self.lookup_target(id);
        match self.names_find(id, name, ns, ty) {
            Some(i) => self.o(id).names.as_ref().unwrap().entries[i].slot,
            None => -1,
        }
    }

    /// Names.put(name, namespace, type, slot).
    pub fn names_put(&mut self, id: ObjId, name: Sym, ns: ObjId, ty: u8, slot: i32) {
        let id = self.lookup_target(id);
        let found = self.names_find(id, name, ns, ty);
        let names = self.om(id).names.get_or_insert_with(Names::default);
        let i = match found {
            Some(i) => i,
            None => names.enter(name, ns, ty),
        };
        names.entries[i].slot = slot;
    }

    /// Names.putMask(name, namespace, type).
    pub fn names_put_mask(&mut self, id: ObjId, name: Sym, ns: ObjId, ty: u8) {
        let id = self.lookup_target(id);
        let found = self.names_find(id, name, ns, ty);
        let names = self.om(id).names.get_or_insert_with(Names::default);
        if found.is_none() {
            names.enter(name, ns, ty);
        }
    }

    /// Names.get(name, type) → Qualifiers (a TreeMap ordered by `ObjectValueCompare`).
    pub fn names_qualifiers(&self, id: ObjId, name: Sym, ty: u8) -> Option<Vec<(ObjId, i32)>> {
        let id = self.lookup_target(id);
        let names = self.o(id).names.as_ref()?;
        let mut q: Vec<(ObjId, i32)> = Vec::new();
        for i in names.bucket(name, ty) {
            let e = &names.entries[i];
            self.qualifiers_put(&mut q, e.ns, e.slot);
        }
        if q.is_empty() { None } else { Some(q) }
    }

    /// `ObjectValueCompare`: names descending, then namespace kind descending.
    pub fn ov_compare(&self, o1: ObjId, o2: ObjId) -> std::cmp::Ordering {
        let r = self.strs.compare(self.o(o2).name, self.o(o1).name);
        if r != std::cmp::Ordering::Equal {
            return r;
        }
        (self.o(o2).ns_kind() as i32 - self.o(o1).ns_kind() as i32).cmp(&0)
    }

    pub fn qualifiers_put(&self, q: &mut Vec<(ObjId, i32)>, ns: ObjId, slot: i32) {
        match q.binary_search_by(|(k, _)| self.ov_compare(*k, ns)) {
            Ok(i) => q[i].1 = slot,
            Err(i) => q.insert(i, (ns, slot)),
        }
    }

    pub fn has_name(&mut self, id: ObjId, kind: i32, name: Sym, qualifier: ObjId) -> bool {
        if let ObjKind::Wrapper(w) = self.o(id).kind {
            return self.has_name(w, kind, name, qualifier);
        }
        if self.is_type(id) && !self.td(id).resolved {
            self.resolve_type(id);
        }
        self.has_name_obj(id, kind, name, qualifier)
    }

    fn has_name_obj(&mut self, id: ObjId, kind: i32, name: Sym, qualifier: ObjId) -> bool {
        let o = self.o(id);
        if o.init_only_view && kind != K_SET {
            return false;
        }
        let mut ret = self.names_contains(id, name, qualifier, names_type_from_kind(kind));
        let o = self.o(id);
        if !o.init_only_view && !ret && !o.base_objs.is_empty() {
            let q = if Some(qualifier) == o.protected_ns { o.base_protected_ns.unwrap_or(qualifier) } else { qualifier };
            // ASC passes a null base_protected_ns through; we never see that combination.
            let bases = o.base_objs.clone();
            for b in bases {
                if ret {
                    break;
                }
                ret = self.has_name(b, kind, name, q);
            }
        }
        ret
    }

    pub fn has_name_unqualified(&mut self, id: ObjId, name: Sym, kind: i32) -> bool {
        if let ObjKind::Wrapper(w) = self.o(id).kind {
            return self.has_name_unqualified(w, name, kind);
        }
        if self.is_type(id) && !self.td(id).resolved {
            self.resolve_type(id);
        }
        let o = self.o(id);
        if o.init_only_view && kind != K_SET {
            return false;
        }
        let mut ret = o.names.as_ref().map(|n| n.exist(name, names_type_from_kind(kind))).unwrap_or(false);
        if !o.init_only_view && !ret && !o.base_objs.is_empty() {
            let bases = o.base_objs.clone();
            for b in bases {
                if ret {
                    break;
                }
                ret = self.has_name_unqualified(b, name, kind);
            }
        }
        ret
    }

    /// `hasNames(cx, kind, name, namespaces, search_base_objs)`. `namespaces` may be
    /// temporarily changed (ASC swaps the protected namespace) and is restored.
    pub fn has_names(&mut self, id: ObjId, kind: i32, name: Sym, namespaces: &mut Vec<ObjId>, search_base_objs: bool) -> Option<Vec<ObjId>> {
        if let ObjKind::Wrapper(w) = self.o(id).kind {
            return self.has_names(w, kind, name, namespaces, true);
        }
        if self.is_type(id) && !self.td(id).resolved {
            self.resolve_type(id);
        }
        let o = self.o(id);
        if o.init_only_view && kind != K_SET {
            return None;
        }
        let mut has: Option<Vec<ObjId>> = None;
        let mut protected_index: i32 = -1;
        let mut searched_protected = false;
        let mut matched_protected = false;
        let protected_ns = o.protected_ns;
        let ty = names_type_from_kind(kind);
        if let Some(names) = &o.names
            && !(namespaces.len() > 1 && !names.contains_key_any(name, ty))
        {
            searched_protected = true;
            for (i, &qual) in namespaces.iter().enumerate() {
                if self.names_contains(id, name, qual, ty) {
                    has.get_or_insert_with(Vec::new).push(qual);
                    if Some(qual) == protected_ns {
                        matched_protected = true;
                    }
                }
                if Some(qual) == protected_ns {
                    protected_index = i as i32;
                }
            }
        }
        let o = self.o(id);
        if !o.init_only_view && !o.base_objs.is_empty() && search_base_objs {
            if !searched_protected && protected_ns.is_some() && !matched_protected {
                for (i, &q) in namespaces.iter().enumerate() {
                    if Some(q) == protected_ns {
                        protected_index = i as i32;
                        break;
                    }
                }
            }
            let base_protected = o.base_protected_ns;
            let bases = o.base_objs.clone();
            let swapped = protected_index != -1 && !matched_protected;
            if swapped {
                // ASC stores base_protected_ns (possibly null) into the list.
                if let Some(bp) = base_protected {
                    namespaces[protected_index as usize] = bp;
                }
            }
            for b in bases {
                if let Some(temp) = self.has_names(b, kind, name, namespaces, true) {
                    match &mut has {
                        None => has = Some(temp),
                        Some(h) => h.extend(temp),
                    }
                }
            }
            if swapped && let Some(p) = protected_ns {
                namespaces[protected_index as usize] = p;
            }
        }
        has
    }

    /// `get(name, qualifier, type)` with base-object fallback.
    fn get_index(&self, id: ObjId, name: Sym, qualifier: ObjId, ty: u8) -> i32 {
        let id = self.lookup_target(id);
        let mut ret = self.names_get(id, name, qualifier, ty);
        if ret == -1 {
            let o = self.o(id);
            if !o.base_objs.is_empty() {
                let q = if Some(qualifier) == o.protected_ns { o.base_protected_ns.unwrap_or(qualifier) } else { qualifier };
                for &b in &o.base_objs {
                    if ret != -1 {
                        break;
                    }
                    ret = self.get_index(b, name, q, ty);
                }
            }
        }
        ret
    }

    /// `ObjectValue.get(cx, name, qualifier)`: the GET slot.
    pub fn get_named_slot(&self, id: ObjId, name: Sym, qualifier: ObjId) -> Option<SlotIdx> {
        let i = self.get_index(id, name, qualifier, GET_NAMES);
        self.get_slot(id, i)
    }

    pub fn define_name(&mut self, id: ObjId, kind: i32, name: Sym, qualifier: ObjId, slot_index: i32) -> i32 {
        let id = self.lookup_target(id);
        if self.o(id).names.is_none() {
            self.om(id).names = Some(Names::default());
        }
        if self.has_name(id, kind, name, qualifier) {
            0
        } else {
            self.names_put(id, name, qualifier, names_type_from_kind(kind), slot_index);
            1
        }
    }

    pub fn define_names(&mut self, id: ObjId, kind: i32, name: Sym, namespaces: &[ObjId], slot_index: i32) {
        let id = self.lookup_target(id);
        if self.o(id).names.is_none() {
            self.om(id).names = Some(Names::default());
        }
        for &ns in namespaces {
            self.names_put(id, name, ns, names_type_from_kind(kind), slot_index);
        }
    }

    pub fn add_slot_object(&mut self, slot: Slot) -> SlotIdx {
        self.slots.push(slot);
        SlotIdx(self.slots.len() as u32 - 1)
    }

    /// `Slots.put`: insert keeping ids sorted; an existing id is kept.
    pub fn add_slot(&mut self, id: ObjId, slot: SlotIdx) {
        let id = self.lookup_target(id);
        let sid = self.s(slot).id;
        let pos = {
            let slots = &self.o(id).slots;
            let mut lo: i64 = -1;
            let mut hi: i64 = slots.len() as i64;
            let mut found = false;
            while hi - lo > 1 {
                let pivot = (lo + hi) >> 1;
                let test = self.s(slots[pivot as usize]).id;
                if sid == test {
                    found = true;
                    break;
                } else if sid < test {
                    hi = pivot;
                } else {
                    lo = pivot;
                }
            }
            if found { None } else { Some(hi as usize) }
        };
        if let Some(p) = pos {
            self.om(id).slots.insert(p, slot);
        }
    }

    /// `ObjectValue.nextSlotID`.
    fn next_slot_id_for(&mut self, id: ObjId) -> i32 {
        match self.om(id).slot_ids.as_mut().and_then(|c| c.next_slot_id()) {
            Some(sid) => sid,
            None => self.get_next_slot_id(),
        }
    }

    pub fn add_variable_slot(&mut self, id: ObjId, ty: Option<ObjId>, var_index: i32) -> i32 {
        let id = self.lookup_target(id);
        let ti = ty.map(|t| self.default_type_info(t));
        let sid = self.next_slot_id_for(id);
        let mut s = Slot::new(ti, sid, SlotKind::Variable { var_index, typeref: None, method_name: None });
        s.declared_by = Some(id);
        let si = self.add_slot_object(s);
        self.add_slot(id, si);
        sid
    }

    pub fn add_method_slot(&mut self, id: ObjId, ty: Option<ObjId>) -> i32 {
        let id = self.lookup_target(id);
        let ti = ty.map(|t| self.default_type_info(t));
        let sid = self.next_slot_id_for(id);
        let mut s = Slot::new(ti, sid, SlotKind::Method { method_name: Sym::EMPTY, method_id: -1, decl_styles: None });
        s.declared_by = Some(id);
        let si = self.add_slot_object(s);
        self.add_slot(id, si);
        sid
    }

    pub fn add_slot_implicit(&mut self, id: ObjId, slot_index: i32, kind: i32, ty: Option<ObjId>) -> i32 {
        let id = self.lookup_target(id);
        let index = self.add_method_slot(id, ty);
        if let Some(s) = self.get_slot(id, slot_index) {
            self.sm(s).implicit(kind, index);
        }
        index
    }

    pub fn add_slot_overload1(&mut self, id: ObjId, slot_index: i32, ty: Option<ObjId>, t1: ObjId) -> i32 {
        let id = self.lookup_target(id);
        let index = self.add_method_slot(id, ty);
        if let Some(s) = self.get_slot(id, slot_index) {
            let ov = self.sm(s).unary_overloads.get_or_insert_with(Vec::new);
            match ov.iter_mut().find(|(k, _)| *k == t1) {
                Some(e) => e.1 = index,
                None => ov.push((t1, index)),
            }
        }
        let ti = self.default_type_info(t1);
        if let Some(s) = self.get_slot(id, index) {
            self.sm(s).add_type(ti);
        }
        index
    }

    pub fn add_slot_overload2(&mut self, id: ObjId, slot_index: i32, ty: Option<ObjId>, t1: ObjId, t2: ObjId) -> i32 {
        let id = self.lookup_target(id);
        let index = self.add_method_slot(id, ty);
        if let Some(s) = self.get_slot(id, slot_index) {
            let ov = self.sm(s).binary_overloads.get_or_insert_with(Vec::new);
            let inner = vec![(t2, index)];
            match ov.iter_mut().find(|(k, _)| *k == t1) {
                Some(e) => e.1 = inner,
                None => ov.push((t1, inner)),
            }
        }
        let a = self.default_type_info(t1);
        let b = self.default_type_info(t2);
        if let Some(s) = self.get_slot(id, index) {
            self.sm(s).add_type(a);
            self.sm(s).add_type(b);
        }
        index
    }

    /// `getSlot(cx, index)`: this object's slot with that id, else a base object's.
    pub fn get_slot(&self, id: ObjId, index: i32) -> Option<SlotIdx> {
        let id = self.lookup_target(id);
        let o = self.o(id);
        let slots = &o.slots;
        let mut ret = None;
        if !slots.is_empty() {
            let mut lo: i64 = 0;
            let mut hi: i64 = slots.len() as i64 - 1;
            let skip = hi > lo && (index < self.s(slots[lo as usize]).id || index > self.s(slots[hi as usize]).id);
            if !skip {
                while lo <= hi {
                    let pivot = (lo + hi) >> 1;
                    let s = slots[pivot as usize];
                    let t = self.s(s).id;
                    if index == t {
                        ret = Some(s);
                        break;
                    } else if index < t {
                        hi = pivot - 1;
                    } else {
                        lo = pivot + 1;
                    }
                }
            }
        }
        if ret.is_none() {
            for &b in &o.base_objs {
                ret = self.get_slot(b, index);
                if ret.is_some() {
                    break;
                }
            }
        }
        ret
    }

    /// `ObjectValue.proto()` (`TypeValue.proto()` is always null).
    pub fn proto(&self, id: ObjId) -> Option<ObjId> {
        let id = self.lookup_target(id);
        if self.is_type(id) { None } else { self.o(id).proto }
    }

    pub fn get_slot_index(&mut self, id: ObjId, kind: i32, name: Sym, qualifier: Option<ObjId>) -> i32 {
        let id = self.lookup_target(id);
        let qualifier = match qualifier {
            Some(q) => q,
            None => self.public_namespace(),
        };
        let ty = names_type_from_kind(kind);
        if !self.has_name_unqualified(id, name, kind) {
            match self.proto(id) {
                Some(p) => self.get_slot_index(p, kind, name, Some(qualifier)),
                None => -1,
            }
        } else {
            self.get_index(id, name, qualifier, ty)
        }
    }

    pub fn get_implicit_index(&self, id: ObjId, slot_index: i32, kind: i32) -> i32 {
        let id = self.lookup_target(id);
        let index = match self.get_slot(id, slot_index) {
            Some(s) => self.s(s).implies(kind),
            None => 0,
        };
        if index != 0 { index } else { slot_index }
    }

    pub fn add_var(&mut self, id: ObjId) -> i32 {
        let o = self.om(id);
        o.var_count += 1;
        o.var_count - 1
    }

    /// `ObjectValue.getType(cx)`.
    pub fn obj_type(&mut self, id: ObjId) -> TiId {
        if self.is_type(id) {
            let tt = self.type_type();
            return self.default_type_info(tt);
        }
        match self.o(id).ty {
            Some(t) => t,
            None => {
                let nt = self.no_type();
                self.default_type_info(nt)
            }
        }
    }

    pub fn is_dynamic(&self, id: ObjId) -> bool {
        if self.is_type(id) {
            return false;
        }
        self.o(id).builder.map(|b| self.b(b).is_dynamic).unwrap_or(false)
    }

    pub fn is_final(&self, id: ObjId) -> bool {
        self.o(id).builder.map(|b| self.b(b).is_final).unwrap_or(false)
    }

    pub fn is_interface(&self, id: ObjId) -> bool {
        let id = self.lookup_target(id);
        match self.o(id).builder {
            Some(b) => matches!(&self.b(b).kind, BuilderKind::Class { is_interface: true, .. }),
            None => false,
        }
    }

    pub fn can_early_bind(&self, id: ObjId) -> bool {
        let id = self.lookup_target(id);
        match self.o(id).builder {
            Some(b) => match &self.b(b).kind {
                BuilderKind::Instance { can_early_bind, .. } => *can_early_bind,
                _ => true,
            },
            None => true,
        }
    }

    pub fn add_base_obj(&mut self, id: ObjId, base: ObjId) {
        let o = self.om(id);
        if !o.base_objs.contains(&base) {
            o.base_objs.push(base);
        }
    }

    pub fn set_protected_namespaces(&mut self, id: ObjId, prot: Option<ObjId>, base_prot: Option<ObjId>) {
        let o = self.om(id);
        o.protected_ns = prot;
        o.base_protected_ns = base_prot;
    }

    pub fn obj_value_sym(&self, id: ObjId) -> Sym {
        let id = self.lookup_target(id);
        self.o(id).value
    }

    /// `hasValue()` (a wrapper answers for the wrapped object).
    pub fn obj_has_value(&self, id: ObjId) -> bool {
        let id = self.lookup_target(id);
        self.o(id).has_value()
    }

    pub fn boolean_value(&self, id: ObjId) -> bool {
        let id = self.lookup_target(id);
        self.strs.get(self.o(id).value) == "true".encode_utf16().collect::<Vec<_>>().as_slice()
    }

    // ================================================================ TypeValue

    /// `new TypeValue(cx, builder, name, type_id)`.
    pub fn new_type_value(&mut self, builder: BuiId, qname: QName, type_id: i32) -> ObjId {
        let mut o = Obj::plain();
        o.kind = ObjKind::Type(Box::new(TypeData::new(None, type_id)));
        let id = self.alloc_obj(o);
        self.clear_instance(id, builder, None, Sym::EMPTY);
        let full = self.qname_sym(&qname);
        let td = self.tdm(id);
        td.type_id = type_id;
        td.prototype = None;
        td.qname = Some(qname);
        td.baseclass = None;
        td.resolved = false;
        let o = self.om(id);
        o.ty = None;
        o.name = full;
        id
    }

    /// The private `TypeValue(cx, name)` placeholder constructor.
    fn new_placeholder_type(&mut self, qname: QName) -> ObjId {
        let mut o = Obj::plain();
        o.kind = ObjKind::Type(Box::new(TypeData::new(Some(qname), 0)));
        self.alloc_obj(o)
    }

    /// `TypeValue.defineTypeValue`.
    pub fn define_type_value(&mut self, builder: BuiId, qname: QName, type_id: i32) -> ObjId {
        let full = self.qname_sym(&qname);
        match self.user_defined(full) {
            None => {
                let t = self.new_type_value(builder, qname, type_id);
                self.set_user_defined(full, t);
                self.tdm(t).resolved = true;
                t
            }
            Some(t) => {
                self.tdm(t).resolved = true;
                self.clear_instance(t, builder, None, full);
                let (a, b, c) = {
                    let td = self.tdm(t);
                    td.type_id = type_id;
                    td.qname = Some(qname);
                    td.baseclass = None;
                    (td.default_typeinfo, td.explicit_nonnullable_typeinfo, td.explicit_nullable_typeinfo)
                };
                self.om(t).ty = None;
                for ti in [a, b, c].into_iter().flatten() {
                    let ti = self.tim(ti);
                    ti.prototype = None;
                    ti.name = None;
                }
                t
            }
        }
    }

    /// `TypeValue.getTypeValue`: the type for a name, or a placeholder for later.
    pub fn get_type_value(&mut self, qname: &QName) -> ObjId {
        let full = self.qname_sym(qname);
        if let Some(t) = self.user_defined(full) {
            return t;
        }
        let mut ty = None;
        let vector = self.intern("Vector");
        if qname.name == vector
            && let Some(params) = &qname.params
        {
            let indexed_name = params[0].clone();
            let ins = self.qname_sym(&indexed_name);
            let indexed_type = match self.builtin(ins) {
                Some(t) => t,
                None => self.get_type_value(&indexed_name),
            };
            ty = self.td(indexed_type).parameterized_types.get(&full).copied();
            if ty.is_none() {
                let t = self.new_placeholder_type(qname.clone());
                self.tdm(t).indexed_type = Some(indexed_type);
                self.tdm(indexed_type).parameterized_types.insert(full, t);
                ty = Some(t);
            }
        }
        let t = match ty {
            Some(t) => t,
            None => self.new_placeholder_type(qname.clone()),
        };
        self.set_user_defined(full, t);
        t
    }

    pub fn type_qname(&self, t: ObjId) -> Option<&QName> {
        self.td(t).qname.as_ref()
    }

    /// `TypeValue.toString()`.
    pub fn type_name_string(&mut self, t: ObjId) -> String {
        match self.td(t).qname.clone() {
            Some(q) => self.qname_string(&q),
            None => String::new(),
        }
    }

    pub fn type_id(&self, t: ObjId) -> i32 {
        self.td(t).type_id
    }

    /// `TypeValue.includes(cx, type)`.
    pub fn type_includes(&mut self, this: ObjId, mut ty: Option<ObjId>) -> bool {
        let nt = self.no_type();
        if this == nt {
            return true;
        }
        if !self.td(this).resolved {
            self.resolve_type(this);
        }
        if !self.is_interface(this) {
            while let Some(t) = ty {
                if this == t {
                    return true;
                }
                ty = self.td(t).baseclass;
            }
        } else if let Some(t) = ty {
            for iface in self.interface_walk(t) {
                if self.ti(iface).ty == Some(this) {
                    return true;
                }
            }
        }
        false
    }

    pub fn is_numeric_type(&mut self, t: ObjId) -> bool {
        let int = self.int_type();
        let uint = self.uint_type();
        let double = self.double_type();
        let number = self.number_type();
        t == int || t == uint || t == double || t == number || (self.es4_numerics && Some(t) == self.decimal_type())
    }

    pub fn default_type_info(&mut self, t: ObjId) -> TiId {
        if let Some(ti) = self.td(t).default_typeinfo {
            return ti;
        }
        let nullable = self.td(t).is_nullable;
        let ti = self.new_type_info(Some(t), nullable, true);
        self.tdm(t).default_typeinfo = Some(ti);
        ti
    }

    /// `TypeValue.getTypeInfo(nullable)`.
    pub fn type_info(&mut self, t: ObjId, nullable: bool) -> TiId {
        let existing = if nullable { self.td(t).explicit_nullable_typeinfo } else { self.td(t).explicit_nonnullable_typeinfo };
        let ti = match existing {
            Some(ti) => ti,
            None => {
                let ti = self.new_type_info(Some(t), nullable, false);
                if nullable {
                    self.tdm(t).explicit_nullable_typeinfo = Some(ti);
                } else {
                    self.tdm(t).explicit_nonnullable_typeinfo = Some(ti);
                }
                ti
            }
        };
        let proto = self.td(t).prototype;
        if self.ti_prototype(ti) == proto {
            // An ObjectValueWrapper around the prototype, typed with this TypeInfo.
            let mut w = Obj::plain();
            if let Some(p) = proto {
                w.kind = ObjKind::Wrapper(p);
                w.builder = self.o(p).builder;
            }
            w.ty = Some(ti);
            let wid = self.alloc_obj(w);
            self.tim(ti).prototype = Some(wid);
        }
        ti
    }

    /// `TypeValue.resolve`: instantiate a parameterized type that AbcParser referenced.
    pub fn resolve_type(&mut self, t: ObjId) -> bool {
        if self.td(t).resolved {
            return true;
        }
        if self.td(t).indexed_type.is_some()
            && let Some(q) = self.td(t).qname.clone()
            && q.params.is_some()
        {
            self.instantiate_parameterized_type(&q);
        }
        self.td(t).resolved
    }

    /// `TypeValue.instantiateParameterizedType`.
    pub fn instantiate_parameterized_type(&mut self, pname: &QName) -> ObjId {
        let cframe = self.get_type_value(pname);
        if self.td(cframe).resolved {
            return cframe;
        }
        let full = self.qname_sym(pname);
        let prot_ns = self.get_namespace(full, NS_PROTECTED);
        let sprot_ns = self.get_namespace(full, NS_STATIC_PROTECTED);
        let cb = self.new_builder(BuilderKind::class(prot_ns, sprot_ns), Some(pname.clone()));
        let cframe = self.define_type_value(cb, pname.clone(), TYPE_OBJECT);
        let tt = self.type_type();
        let tti = self.default_type_info(tt);
        self.om(cframe).ty = Some(tti);
        let ib = self.new_builder(BuilderKind::instance(), Some(pname.clone()));
        let iframe = self.new_obj_built(ib, Some(cframe));
        self.tdm(cframe).prototype = Some(iframe);
        let generic = self.vector_obj_type();
        self.inherit_class_slots_static(cframe, iframe, generic);
        // copyInstantiationData
        let gb = self.o(generic).builder.unwrap();
        let fin = self.b(gb).is_final;
        let cb = self.o(cframe).builder.unwrap();
        self.bm(cb).is_final = fin;
        cframe
    }

    // ================================================================ TypeInfo

    pub fn new_type_info(&mut self, ty: Option<ObjId>, nullable: bool, is_default: bool) -> TiId {
        let prototype = ty.and_then(|t| self.td(t).prototype);
        self.tis.push(TypeInfo { is_nullable: nullable, is_default, ty, prototype, name: None });
        TiId(self.tis.len() as u32 - 1)
    }

    pub fn ti_type(&self, ti: TiId) -> Option<ObjId> {
        self.ti(ti).ty
    }

    /// `getTypeValue()` where ASC assumes it is non-null.
    pub fn tv(&self, ti: TiId) -> ObjId {
        self.ti(ti).ty.expect("TypeInfo without a type")
    }

    pub fn ti_type_id(&self, ti: TiId) -> i32 {
        self.type_id(self.tv(ti))
    }

    pub fn ti_prototype(&mut self, ti: TiId) -> Option<ObjId> {
        if self.ti(ti).prototype.is_none() {
            let p = self.ti(ti).ty.and_then(|t| self.td(t).prototype);
            self.tim(ti).prototype = p;
        }
        self.ti(ti).prototype
    }

    pub fn ti_includes(&mut self, this: TiId, other: TiId) -> bool {
        if self.es4_nullability && !self.ti(this).is_nullable && self.ti(other).is_nullable {
            false
        } else {
            let a = self.tv(this);
            let b = self.ti(other).ty;
            self.type_includes(a, b)
        }
    }

    pub fn ti_is_numeric(&mut self, ti: TiId) -> bool {
        match self.ti(ti).ty {
            Some(t) => self.is_numeric_type(t),
            None => false,
        }
    }

    /// `TypeInfo.getName(cx)`.
    pub fn ti_name(&mut self, ti: TiId) -> QName {
        if let Some(n) = &self.ti(ti).name {
            return n.clone();
        }
        let t = self.tv(ti);
        let mut name = self.td(t).qname.clone().expect("type without a name");
        if self.es4_nullability && !self.ti(ti).is_default {
            let suffix = if self.ti(ti).is_nullable { "?" } else { "!" };
            let s = format!("{}{}", self.str(name.name), suffix);
            name = QName { ns: name.ns, name: self.intern(&s), params: None };
        }
        self.tim(ti).name = Some(name.clone());
        name
    }

    pub fn ti_name_string(&mut self, ti: TiId) -> String {
        let q = self.ti_name(ti);
        self.qname_string(&q)
    }

    pub fn ti_is_interface(&self, ti: TiId) -> bool {
        self.is_interface(self.tv(ti))
    }

    // ================================================================ InterfaceWalker

    /// ASC `InterfaceWalker`: the interfaces a type implements, in ASC's order.
    pub fn interface_walk(&self, ty: ObjId) -> Vec<TiId> {
        super::walkers::interface_walk(self, ty)
    }
}

impl Default for Cx {
    fn default() -> Cx {
        Cx::new()
    }
}
