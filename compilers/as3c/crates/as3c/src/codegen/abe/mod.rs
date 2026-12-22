//! Port of ASC's `ActionBlockEmitter`: the constant pools and info tables of the ABC file being
//! built, and the instructions of the method being compiled (with stack, scope and local
//! accounting, branch patching and debug info).
//!
//! Strings are `Sym`s of the semantic world; pools dedupe by the encoded bytes, as ASC does.

use std::collections::HashMap;

use super::consts::*;
use super::factory::{self, Bytes};
use crate::sema::cx::Cx;
use crate::sema::intern::Sym;
use crate::sema::world::*;

mod control;
mod props;
mod raw;
mod values;

pub const MAJOR: i32 = 46;
pub const MINOR: i32 = 16;

pub const IKIND_PUSH: i32 = 1;
pub const IKIND_OTHER: i32 = 2;
pub const IKIND_COERCE: i32 = 3;

/// A constant pool: entries in order, deduplicated by their bytes.
#[derive(Debug, Default, Clone)]
pub struct Pool {
    pub entries: Vec<Bytes>,
    map: HashMap<Bytes, i32>,
}

impl Pool {
    /// `add*Constant`: the 1-based index of the entry.
    pub fn add(&mut self, bytes: Bytes) -> i32 {
        if let Some(&i) = self.map.get(&bytes) {
            return i + 1;
        }
        self.map.insert(bytes.clone(), self.entries.len() as i32);
        self.entries.push(bytes);
        self.entries.len() as i32
    }
}

/// `ExceptionBlock`.
#[derive(Debug, Default, Clone)]
pub struct ExceptionBlock {
    pub try_start: i32,
    pub try_end: i32,
    pub fixups: Vec<i32>,
    pub finally_addrs: Vec<i32>,
    pub scope_index: i32,
    pub has_finally: bool,
    pub cur_locals: i32,
    pub loop_index: i32,
}

/// `DebugInfo`.
#[derive(Debug, Default, Clone)]
pub struct DebugInfo {
    pub debug_linenum: i32,
    pub debug_linenum_dirty: bool,
    pub debug_file: Option<String>,
    pub suppress_debug_method: bool,
    pub debug_file_dirty: bool,
}

#[derive(Debug)]
pub struct Abe {
    // ---- ActionBlock
    pub minor_version: i32,
    pub major_version: i32,
    pub methods: Vec<Bytes>,
    pub metadata: Vec<Bytes>,
    pub bodies: Vec<Bytes>,
    bodies_map: HashMap<Bytes, i32>,
    pub classes: Vec<Bytes>,
    pub instances: Vec<Bytes>,
    pub scripts: Vec<Bytes>,
    pub utf8: Pool,
    pub mn: Pool,
    pub nss: Pool,
    pub ns: Pool,
    pub doubles: Pool,
    pub uints: Pool,
    pub ints: Pool,
    pub decimals: Pool,
    pub exception_count: i32,
    pub exception_table: Bytes,
    /// `ab.code`: the method being compiled.
    pub code: Bytes,
    pub has_code: bool,

    // ---- emitter state
    pub max_locals: i32,
    pub cur_locals: i32,
    pub max_stack: i32,
    pub cur_stack: i32,
    pub max_scope: i32,
    pub cur_scope: i32,
    pub max_params: i32,
    pub exception_blocks: Vec<ExceptionBlock>,
    pub if_addrs: Vec<i32>,
    pub try_addrs: Vec<i32>,
    pub else_addrs: Vec<i32>,
    pub loopbegin_addrs: Vec<i32>,
    pub break_addrs: Vec<Vec<i32>>,
    pub break_scope_depth: Vec<i32>,
    pub break_temp_count: Vec<i32>,
    pub continue_addrs: Vec<Vec<i32>>,
    pub continue_scope_depth: Vec<i32>,
    pub switchbegin_addrs: Vec<i32>,
    pub case_addrs: Vec<Vec<i32>>,
    pub default_addrs: Vec<i32>,
    pub seen_default_case: Vec<i32>,
    pub sets_dxns: bool,
    stack_depth_stack: Vec<i32>,
    scope_depth_stack: Vec<i32>,
    pub last_in: i32,
    pub last_ip: i32,
    method_infos: Vec<Sym>,
    method_infos_map: HashMap<Sym, i32>,
    metadata_infos_map: HashMap<Vec<u16>, i32>,
    class_infos: Vec<QName>,
    package_infos: Vec<Sym>,
    pub emit_debug_info: bool,
    pub emit_code_hints: bool,
    pub debug_info: DebugInfo,
    /// `Emitter` position state (`setPosition` / `setOrigin`).
    pub origin: Option<String>,
    pub ln_num: i32,
    pub col_pos: i32,
    pub pos: i32,
    /// Set where ASC's emitter would throw; the compile then fails like an exception would.
    pub failed: bool,
}

impl Abe {
    pub fn new(cx: &Cx, emit_debug_info: bool, emit_code_hints: bool) -> Abe {
        Abe {
            minor_version: if cx.es4_numerics { MINORwithDECIMAL } else { MINOR },
            major_version: MAJOR,
            methods: Vec::new(),
            metadata: Vec::new(),
            bodies: Vec::new(),
            bodies_map: HashMap::new(),
            classes: Vec::new(),
            instances: Vec::new(),
            scripts: Vec::new(),
            utf8: Pool::default(),
            mn: Pool::default(),
            nss: Pool::default(),
            ns: Pool::default(),
            doubles: Pool::default(),
            uints: Pool::default(),
            ints: Pool::default(),
            decimals: Pool::default(),
            exception_count: 0,
            exception_table: Vec::new(),
            code: Vec::new(),
            has_code: false,
            max_locals: 0,
            cur_locals: 0,
            max_stack: 0,
            cur_stack: 0,
            max_scope: 0,
            cur_scope: 0,
            max_params: 0,
            exception_blocks: Vec::new(),
            if_addrs: Vec::new(),
            try_addrs: Vec::new(),
            else_addrs: Vec::new(),
            loopbegin_addrs: Vec::new(),
            break_addrs: Vec::new(),
            break_scope_depth: Vec::new(),
            break_temp_count: Vec::new(),
            continue_addrs: Vec::new(),
            continue_scope_depth: Vec::new(),
            switchbegin_addrs: Vec::new(),
            case_addrs: Vec::new(),
            default_addrs: Vec::new(),
            seen_default_case: Vec::new(),
            sets_dxns: false,
            stack_depth_stack: Vec::new(),
            scope_depth_stack: Vec::new(),
            last_in: 0,
            last_ip: 0,
            method_infos: Vec::new(),
            method_infos_map: HashMap::new(),
            metadata_infos_map: HashMap::new(),
            class_infos: Vec::new(),
            package_infos: Vec::new(),
            emit_debug_info,
            emit_code_hints: emit_debug_info || emit_code_hints,
            debug_info: DebugInfo { debug_linenum: -1, ..Default::default() },
            origin: None,
            ln_num: 0,
            col_pos: 0,
            pos: 0,
            failed: false,
        }
    }

    // ---------------------------------------------------------------- pools

    pub fn utf8_units(&mut self, s: &[u16]) -> i32 {
        self.utf8.add(factory::constant_utf8(s))
    }

    pub fn utf8_sym(&mut self, cx: &Cx, s: Sym) -> i32 {
        let units = cx.strs.get(s).to_vec();
        self.utf8_units(&units)
    }

    pub fn utf8_str(&mut self, s: &str) -> i32 {
        self.utf8.add(factory::constant_utf8_str(s))
    }

    /// `addBody`.
    pub fn add_body(&mut self, bytes: Bytes) -> i32 {
        if let Some(&i) = self.bodies_map.get(&bytes) {
            return i + 1;
        }
        self.bodies_map.insert(bytes.clone(), self.bodies.len() as i32);
        self.bodies.push(bytes);
        self.bodies.len() as i32
    }

    /// `addClassName(QName)`.
    pub fn add_class_name(&mut self, cx: &mut Cx, name: Option<&QName>) -> i32 {
        let Some(name) = name else { return 0 };
        if cx.qname_string(name) == "*" {
            return 0;
        }
        let ns_index = match name.ns {
            Some(n) => self.add_namespace(cx, n),
            // `addNamespace(null)` dereferences null.
            None => {
                cx.abort = true;
                return 0;
            }
        };
        let name_index = self.utf8_sym(cx, name.name);
        let mut qname_index = self.mn.add(factory::constant_qualified_name(name_index, ns_index, false));
        if let Some(params) = &name.params {
            let mut ps = Vec::with_capacity(params.len());
            for p in params {
                ps.push(self.add_class_name(cx, Some(p)));
            }
            qname_index = self.mn.add(factory::constant_type_name(qname_index, &ps));
        }
        qname_index
    }

    /// `addNamespace(ns)` (API versioning is off).
    pub fn add_namespace(&mut self, cx: &mut Cx, ns: ObjId) -> i32 {
        if ns == cx.any_namespace() {
            return 0;
        }
        let o = cx.o(ns);
        let (uri, is_pkg, kind) = (o.name, o.is_package(), o.ns_kind());
        let uri_index = self.utf8_sym(cx, uri);
        let bytes = if is_pkg {
            factory::constant_package_namespace(uri_index)
        } else {
            match kind {
                NS_INTERNAL => factory::constant_internal_namespace(uri_index),
                NS_PRIVATE => factory::constant_private_namespace(uri_index),
                NS_PROTECTED => factory::constant_protected_namespace(uri_index),
                NS_STATIC_PROTECTED => factory::constant_static_protected_namespace(uri_index),
                _ => factory::constant_namespace(uri_index),
            }
        };
        self.ns.add(bytes)
    }

    /// `makeNamespaceSet(namespaces)`.
    pub fn make_namespace_set(&mut self, cx: &mut Cx, namespaces: &[ObjId]) -> i32 {
        let mut set = std::collections::BTreeSet::new();
        for &n in namespaces {
            set.insert(self.add_namespace(cx, n));
        }
        let v: Vec<i32> = set.into_iter().collect();
        self.nss.add(factory::constant_namespace_set(&v))
    }

    /// `makeMultiname(name, namespaces)`.
    pub fn make_multiname(&mut self, cx: &mut Cx, name: Sym, namespaces: &[ObjId]) -> i32 {
        let name_index = self.utf8_sym(cx, name);
        let set = self.make_namespace_set(cx, namespaces);
        self.mn.add(factory::constant_multiname(name_index, set, false))
    }

    // ---------------------------------------------------------------- infos

    /// `GetMethodInfo(name)`.
    pub fn get_method_info(&mut self, name: Sym) -> i32 {
        if let Some(&id) = self.method_infos_map.get(&name) {
            return id;
        }
        let id = self.method_infos.len() as i32;
        self.method_infos_map.insert(name, id);
        self.method_infos.push(name);
        self.methods.push(Vec::new());
        id
    }

    /// `GetMetadataInfo(key)`.
    fn get_metadata_info(&mut self, key: Vec<u16>) -> i32 {
        if let Some(&id) = self.metadata_infos_map.get(&key) {
            return id;
        }
        let id = self.metadata_infos_map.len() as i32;
        self.metadata_infos_map.insert(key, id);
        self.metadata.push(Vec::new());
        id
    }

    /// `GetClassInfo(name)`.
    pub fn get_class_info(&mut self, cx: &mut Cx, name: &QName) -> i32 {
        for (i, info) in self.class_infos.iter().enumerate() {
            match qname_equals(info, name) {
                Some(true) => return i as i32,
                Some(false) => {}
                None => {
                    cx.abort = true;
                    return 0;
                }
            }
        }
        self.class_infos.push(name.clone());
        self.classes.push(Vec::new());
        self.instances.push(Vec::new());
        self.class_infos.len() as i32 - 1
    }

    /// `GetPackageInfo(name)`.
    pub fn get_package_info(&mut self, name: Sym) -> i32 {
        if let Some(i) = self.package_infos.iter().position(|&n| n == name) {
            return i as i32;
        }
        self.package_infos.push(name);
        self.scripts.push(Vec::new());
        self.package_infos.len() as i32 - 1
    }

    /// `emit(bytes)`: the ABC file.
    pub fn emit(&self) -> Bytes {
        factory::action_block(&factory::AbcParts {
            minor: self.minor_version,
            major: self.major_version,
            ints: &self.ints.entries,
            uints: &self.uints.entries,
            doubles: &self.doubles.entries,
            decimals: &self.decimals.entries,
            utf8: &self.utf8.entries,
            mns: &self.mn.entries,
            nss: &self.nss.entries,
            ns: &self.ns.entries,
            methods: &self.methods,
            metadata: &self.metadata,
            instances: &self.instances,
            classes: &self.classes,
            scripts: &self.scripts,
            bodies: &self.bodies,
        })
    }

    // ---------------------------------------------------------------- methods

    /// `StartMethod(name, param_count, local_count, temp_count, needs_activation, needs_arguments)`.
    #[allow(clippy::too_many_arguments)]
    pub fn start_method(
        &mut self,
        cx: &Cx,
        name: Sym,
        param_count: i32,
        local_count: i32,
        temp_count: i32,
        needs_activation: bool,
        needs_arguments: i32,
    ) {
        self.cur_stack = 0;
        self.max_stack = 0;
        self.cur_scope = 0;
        self.max_scope = 0;
        self.max_params = param_count + 1;
        self.cur_locals = if !needs_activation {
            param_count + local_count + temp_count + 1
        } else {
            param_count + temp_count + if needs_arguments != 0 { 1 } else { 0 } + 1
        };
        self.max_locals = self.cur_locals;
        self.code = Vec::new();
        self.has_code = true;
        self.last_in = IKIND_OTHER;
        let n = cx.str(name);
        if n == "$init" {
            self.method_infos_map.remove(&name);
        }
        self.get_method_info(name);
        self.debug_info.debug_file_dirty = true;
        self.debug_info.debug_linenum_dirty = true;
        self.debug_info.suppress_debug_method = n.contains("$iinit") || n.contains("$cinit");
        self.sets_dxns = false;
    }

    /// `FinishMethod(...)`.
    #[allow(clippy::too_many_arguments)]
    pub fn finish_method(
        &mut self,
        cx: &mut Cx,
        name: Sym,
        ty: Option<TiId>,
        activation: Option<ObjId>,
        needs_arguments: i32,
        scope_depth: i32,
        debug_name: &[u16],
        is_native: bool,
        is_interface: bool,
        arg_names: Option<&[Sym]>,
    ) -> i32 {
        let method_info = self.get_method_info(name);
        let mut traits = Vec::new();
        if let Some(a) = activation {
            self.finish_traits(cx, a, &mut traits);
        }
        let mut flags = needs_arguments;
        if activation.is_some() {
            flags |= METHOD_Activation;
        }
        let debug_name_index = if self.emit_code_hints { self.utf8_units(debug_name) } else { self.utf8_units(&[]) };
        if is_native {
            flags |= METHOD_Native;
        }
        if self.sets_dxns {
            flags |= METHOD_Setsdxns;
        }
        let return_type = match ty {
            Some(t) => {
                let q = cx.ti_name(t);
                self.add_class_name(cx, Some(&q))
            }
            None => 0,
        };
        let mut param_types = Vec::new();
        let mut param_values = Vec::new();
        let mut param_kinds = Vec::new();
        let scope = cx.scope();
        let slots = cx.o(scope).slots.clone();
        let mut value_required = false;
        let mut it = slots.into_iter();
        let mut i = 1;
        while i < self.max_params {
            let Some(slot) = it.next() else { break };
            let Some(st) = cx.s(slot).ty else {
                cx.abort = true;
                return method_info;
            };
            let q = cx.ti_name(st);
            let type_index = self.add_class_name(cx, Some(&q));
            param_types.push(type_index);
            let mut value_index = 0;
            let mut value_kind = 0u8;
            if let Some(iv) = self.initializer_value(cx, slot) {
                value_required = true;
                let (vi, vk) = self.default_value(cx, iv);
                value_index = vi;
                value_kind = vk as u8;
            }
            if value_required {
                param_values.push(value_index);
                param_kinds.push(value_kind);
            }
            i += 1;
        }
        if value_required {
            flags |= METHOD_HasOptional;
        }
        let mut param_names = Vec::new();
        if self.emit_code_hints
            && let Some(names) = arg_names
        {
            flags |= METHOD_HasParamNames;
            for &n in names {
                param_names.push(self.utf8_sym(cx, n));
            }
        }
        let mut mi = std::mem::take(&mut self.methods[method_info as usize]);
        factory::method_info(
            &mut mi,
            self.max_params - 1,
            return_type,
            &param_types,
            &param_values,
            &param_kinds,
            &param_names,
            debug_name_index,
            flags,
        );
        self.methods[method_info as usize] = mi;
        if !is_native && !is_interface {
            let body = factory::method_body(
                self.max_stack,
                self.max_locals,
                scope_depth,
                scope_depth + self.max_scope,
                &self.code,
                self.exception_count,
                &self.exception_table,
                &traits,
                method_info,
            );
            self.add_body(body);
        }
        self.cur_locals = 0;
        self.max_locals = 0;
        self.exception_count = 0;
        self.exception_table.clear();
        self.clear_position_info();
        method_info
    }

    /// `slot.getInitializerValue()`: the slot's value as an ObjectValue (a ReferenceValue there
    /// makes ASC throw).
    fn initializer_value(&self, cx: &mut Cx, slot: SlotIdx) -> Option<ObjId> {
        cx.slot_initializer_value(slot)
    }

    /// The value index and kind of a default value (FinishMethod's and getValueIndex/Kind's
    /// shared logic).
    fn default_value(&mut self, cx: &mut Cx, iv: ObjId) -> (i32, i32) {
        let value = cx.o(iv).value;
        let vstr: Vec<u16> = cx.strs.get(value).to_vec();
        let t = cx.o(iv).ty.and_then(|t| cx.ti(t).ty);
        let bt = cx.boolean_type();
        let st = cx.string_type();
        let it = cx.int_type();
        let dt = cx.double_type();
        let ut = cx.uint_type();
        let nt = cx.null_type();
        let vt = cx.void_type();
        let is_true = String::from_utf16_lossy(&vstr) == "true";
        if t == Some(bt) {
            let k = if is_true { CONSTANT_True } else { CONSTANT_False };
            (k, k)
        } else if t == Some(st) {
            (self.utf8_units(&vstr), CONSTANT_Utf8)
        } else if t == Some(it) {
            let v = self.number(cx, &vstr);
            (self.ints.add(factory::constant_integer(v.int_value())), CONSTANT_Integer)
        } else if t == Some(dt) || t == Some(ut) {
            // `cx.abcVersion(Features.TARGET_AVM1)` is always true (abc_version >= 0), so uint
            // defaults are written as doubles.
            let v = self.number(cx, &vstr);
            (self.doubles.add(factory::constant_double(v.double_value())), CONSTANT_Double)
        } else if t == Some(nt) {
            (CONSTANT_Null, CONSTANT_Null)
        } else if t == Some(vt) {
            (0, 0)
        } else if cx.o(iv).is_namespace_value() {
            (self.add_namespace(cx, iv), CONSTANT_Namespace)
        } else {
            (0, 0)
        }
    }

    fn number(&mut self, cx: &mut Cx, s: &[u16]) -> crate::sema::numbers::NumberConstant {
        match cx.number_literal(s) {
            Ok((v, _)) => v,
            Err(_) => {
                // Java throws NumberFormatException here.
                cx.abort = true;
                crate::sema::numbers::NumberConstant::Int(0)
            }
        }
    }

    /// `getValueIndex(obj)` / `getValueKind(obj)` for slot traits. They differ from the
    /// parameter defaults in two places: a void value has kind `CONSTANT_Null`, and the namespace
    /// test is `cx.isNamespace(obj)`.
    fn trait_value(&mut self, cx: &mut Cx, iv: ObjId) -> (i32, i32) {
        let t = cx.o(iv).ty.and_then(|t| cx.ti(t).ty);
        let vt = cx.void_type();
        if t == Some(vt) {
            return (0, CONSTANT_Null);
        }
        let known = [cx.boolean_type(), cx.string_type(), cx.int_type(), cx.double_type(), cx.uint_type(), cx.null_type()];
        if t.map(|t| known.contains(&t)).unwrap_or(false) {
            return self.default_value(cx, iv);
        }
        if cx.is_namespace(Some(iv)) {
            return (self.add_namespace(cx, iv), CONSTANT_Namespace);
        }
        (0, 0)
    }

    // ---------------------------------------------------------------- classes and scripts

    /// `FinishClass(cx, name, basename, is_dynamic, is_final, is_interface, is_nullable)`.
    #[allow(clippy::too_many_arguments)]
    pub fn finish_class(
        &mut self,
        cx: &mut Cx,
        name: &QName,
        basename: Option<&QName>,
        is_dynamic: bool,
        is_final: bool,
        is_interface: bool,
        is_nullable: bool,
    ) {
        let mut static_traits = Vec::new();
        let mut instance_traits = Vec::new();
        let mut interfaces = Vec::new();
        let scope_depth = cx.scopes.len() as i32;
        let mut protected_namespace = None;
        if !is_interface {
            let Some(obj) = cx.scope_at(scope_depth - 2) else { return };
            protected_namespace = cx.class_protected_namespace(obj);
            self.finish_traits(cx, obj, &mut static_traits);
        }
        {
            let Some(obj) = cx.scope_at(scope_depth - 1) else { return };
            let refs = match cx.o(obj).builder.map(|b| cx.b(b).kind.clone()) {
                Some(crate::sema::builder::BuilderKind::Instance { interface_refs, .. }) => interface_refs,
                _ => {
                    // `bui.interface_refs` on a null InstanceBuilder.
                    cx.abort = true;
                    return;
                }
            };
            for r in refs {
                let name = cx.r(r).name;
                let nss = cx.ref_namespaces(r).to_vec();
                interfaces.push(self.make_multiname(cx, name, &nss));
            }
            self.finish_traits(cx, obj, &mut instance_traits);
        }
        let qname_index = self.add_class_name(cx, Some(name));
        let base_index = match basename {
            Some(b) => self.add_class_name(cx, Some(b)),
            None => 0,
        };
        let iinit_info = {
            let obj = cx.scope();
            let c = cx.intern("$construct");
            let pns = cx.public_namespace();
            let slot_id = cx.get_slot_index(obj, K_GET, c, Some(pns));
            let slot_id = cx.get_implicit_index(obj, slot_id, K_EMPTY);
            match cx.get_slot(obj, slot_id) {
                Some(s) => {
                    let mn = cx.s(s).method_name();
                    self.get_method_info(mn)
                }
                None => {
                    cx.abort = true;
                    return;
                }
            }
        };
        let class_info = self.get_class_info(cx, name);
        let mut flags = 0;
        if !is_dynamic {
            flags |= CLASS_FLAG_sealed;
        }
        if is_final {
            flags |= CLASS_FLAG_final;
        }
        if is_interface {
            flags |= CLASS_FLAG_interface;
        }
        if !is_nullable {
            flags |= CLASS_FLAG_non_nullable;
        }
        let protected_index = match protected_namespace {
            Some(p) => self.add_namespace(cx, p),
            None => 0,
        };
        if protected_index != 0 {
            flags |= CLASS_FLAG_protected;
        }
        let mut inst = std::mem::take(&mut self.instances[class_info as usize]);
        factory::instance_info(&mut inst, qname_index, base_index, flags, protected_index, &interfaces, iinit_info, &instance_traits);
        self.instances[class_info as usize] = inst;
        let qs = cx.qname_string(name);
        let cinit_name = cx.intern(&format!("{qs}$cinit"));
        let cinit_info = self.get_method_info(cinit_name);
        let mut cls = std::mem::take(&mut self.classes[class_info as usize]);
        factory::class_info(&mut cls, cinit_info, &static_traits);
        self.classes[class_info as usize] = cls;
    }

    /// `FinishProgram(cx, name, init_info)`.
    pub fn finish_program(&mut self, cx: &mut Cx, name: Sym, init_info: i32) {
        let obj = cx.scope();
        let mut traits = Vec::new();
        self.finish_traits(cx, obj, &mut traits);
        let package_info = self.get_package_info(name);
        let mut sc = std::mem::take(&mut self.scripts[package_info as usize]);
        factory::script_info(&mut sc, init_info, &traits);
        self.scripts[package_info as usize] = sc;
    }

    /// `FinishTraits(obj, traits)` (`Builder.removeBuilderNames` is true: walk the object's names
    /// in insertion order, one namespace at a time).
    fn finish_traits(&mut self, cx: &mut Cx, obj: ObjId, traits: &mut Vec<Bytes>) {
        let target = cx.lookup_target(obj);
        let Some(names) = cx.o(target).names.clone() else { return };
        for e in &names.entries {
            let slot_id = e.slot;
            if slot_id < 1 {
                continue;
            }
            let Some(s) = cx.get_slot(obj, slot_id) else { continue };
            if e.ns == cx.st.loop_label_namespace {
                continue;
            }
            if cx.s(s).declared_by != Some(obj) {
                continue;
            }
            let is_var = cx.s(s).is_variable();
            if is_var && e.ty != SET_NAMES {
                self.add_slot_trait(cx, obj, traits, e.name, e.ns);
            }
            if !is_var {
                let mut kind = TRAIT_Method;
                if cx.s(s).is_getter() {
                    kind = TRAIT_Getter;
                }
                if e.ty == SET_NAMES {
                    kind = TRAIT_Setter;
                }
                self.add_method_trait(cx, kind, obj, traits, e.name, e.ns);
            }
            if cx.abort {
                return;
            }
        }
    }

    /// `addSlotTrait(obj, traits, name, quals)` with a single qualifier.
    fn add_slot_trait(&mut self, cx: &mut Cx, obj: ObjId, traits: &mut Vec<Bytes>, name: Sym, ns: ObjId) {
        let bui = cx.o(obj).builder;
        let slot_index = cx.get_slot_index(obj, K_GET, name, Some(ns));
        let Some(slot) = cx.get_slot(obj, slot_index) else {
            cx.abort = true;
            return;
        };
        let var_offset = bui.map(|b| cx.b(b).var_offset).unwrap_or(0);
        let var_index = cx.s(slot).var_index() + var_offset + 1;
        if cx.s(slot).declared_by != Some(obj) {
            return;
        }
        let ns_index = self.add_namespace(cx, ns);
        let name_index = self.utf8_sym(cx, name);
        let qname_index = self.mn.add(factory::constant_qualified_name(name_index, ns_index, false));
        let objval = self.initializer_value(cx, slot);
        let mut value_index = 0;
        let mut value_kind = 0;
        let kind;
        let info;
        let class_builder = objval.and_then(|o| cx.o(o).builder).filter(|&b| cx.b(b).is_class());
        if let Some(cb) = class_builder {
            kind = TRAIT_Class;
            let Some(cn) = cx.b(cb).classname.clone() else {
                cx.abort = true;
                return;
            };
            info = self.get_class_info(cx, &cn);
        } else {
            kind = if cx.s(slot).is_const() { TRAIT_Const } else { TRAIT_Var };
            if let Some(o) = objval {
                let (vi, vk) = self.trait_value(cx, o);
                value_index = vi;
                value_kind = vk;
            }
            let Some(st) = cx.s(slot).ty else {
                cx.abort = true;
                return;
            };
            let q = cx.ti_name(st);
            info = self.add_class_name(cx, Some(&q));
        }
        let md = cx.s(slot).metadata.clone();
        let md_indices = self.add_metadata(cx, md.as_deref());
        let early = cx.can_early_bind(obj);
        let mut t = Vec::new();
        factory::trait_info(&mut t, qname_index, kind, if early { var_index } else { 0 }, info, value_index, value_kind, md_indices.as_deref());
        // ASC pushes an empty entry, fills it in place, then `addBytesToTable` finds it (or an
        // equal earlier one): the trait is always appended.
        traits.push(t);
    }

    /// `addMetadata(list)`.
    fn add_metadata(&mut self, cx: &mut Cx, md: Option<&[MetaData]>) -> Option<Vec<i32>> {
        let md = md.filter(|m| !m.is_empty())?;
        let mut out = Vec::with_capacity(md.len());
        for m in md {
            out.push(self.add_metadata_info(cx, m));
        }
        Some(out)
    }

    /// `addMetadataInfo(id, values)`.
    fn add_metadata_info(&mut self, cx: &mut Cx, m: &MetaData) -> i32 {
        let mut key: Vec<u16> = cx.strs.get(m.id).to_vec();
        let name_index = self.utf8_sym(cx, m.id);
        let mut keys = Vec::new();
        let mut values = Vec::new();
        for (k, v) in &m.values {
            match k {
                Some(k) => {
                    keys.push(self.utf8_sym(cx, *k));
                    key.extend_from_slice(cx.strs.get(*k));
                }
                None => keys.push(0),
            }
            key.extend_from_slice(cx.strs.get(*v));
            values.push(self.utf8_sym(cx, *v));
        }
        let idx = self.get_metadata_info(key);
        if self.metadata[idx as usize].is_empty() {
            let mut b = Vec::new();
            factory::metadata_info(&mut b, name_index, &keys, &values);
            // `addBytesToTable(ab.metadata, …)` appends the filled entry (already in the table)
            // only when an equal entry is not found; the filled entry itself is the one that is
            // found, so nothing is appended.
            self.metadata[idx as usize] = b;
        }
        idx
    }

    /// `addMethodTrait(kind, obj, traits, name, quals)` with a single qualifier.
    fn add_method_trait(&mut self, cx: &mut Cx, kind: i32, obj: ObjId, traits: &mut Vec<Bytes>, name: Sym, ns: ObjId) {
        if cx.str(name) == "$construct" {
            return;
        }
        let is_interface = cx.o(obj).ty.map(|t| cx.ti_is_interface(t)).unwrap_or(false);
        let slot_kind = if kind == TRAIT_Setter { K_SET } else { K_GET };
        let slot_index = cx.get_slot_index(obj, slot_kind, name, Some(ns));
        let mut slot = cx.get_slot(obj, slot_index);
        if kind == TRAIT_Method {
            let implicit = cx.get_implicit_index(obj, slot_index, K_EMPTY);
            slot = cx.get_slot(obj, implicit);
        }
        let Some(slot) = slot else { return };
        if cx.s(slot).declared_by != Some(obj) || cx.strs.get(cx.s(slot).method_name()).is_empty() {
            return;
        }
        let slot_value = match cx.s(slot).value() {
            Some(Value::Obj(o)) => Some(o),
            _ => None,
        };
        let md = cx.s(slot).metadata.clone();
        if !is_interface && cx.is_interface(ns) {
            return;
        }
        let mut flags = 0;
        if cx.s(slot).is_final() {
            flags |= TRAIT_FLAG_final;
        }
        if cx.s(slot).is_override() {
            flags |= TRAIT_FLAG_override;
        }
        let ns_index = self.add_namespace(cx, ns);
        let mut method_id = cx.s(slot).method_id();
        let method_info;
        if method_id >= 0 {
            let mn = cx.s(slot).method_name();
            method_info = self.get_method_info(mn);
        } else if let Some(sv) = slot_value
            && cx.o(sv).method_info >= 0
        {
            method_info = cx.o(sv).method_info;
        } else {
            cx.internal_error("internal error");
            return;
        }
        let name_index = self.utf8_sym(cx, name);
        let qname_index = self.mn.add(factory::constant_qualified_name(name_index, ns_index, false));
        let md_indices = self.add_metadata(cx, md.as_deref());
        if method_id < 0 {
            method_id = 0;
        }
        let early = cx.can_early_bind(obj);
        let mut t = Vec::new();
        factory::trait_info(&mut t, qname_index, kind, if early { method_id } else { 0 }, method_info, flags, 0, md_indices.as_deref());
        traits.push(t);
    }

    // ---------------------------------------------------------------- temps, stack, scope

    /// `allocateTemp()`.
    pub fn allocate_temp(&mut self) -> i32 {
        let temp = self.cur_locals;
        self.cur_locals += 1;
        if self.cur_locals > self.max_locals {
            self.max_locals = self.cur_locals;
        }
        temp - 1
    }

    /// `Kill(t)`.
    pub fn kill_temp(&mut self, t: i32) {
        self.w_kill(t + 1);
    }

    /// `freeTemp(t)`.
    pub fn free_temp(&mut self, t: i32) {
        self.w_kill(t + 1);
        self.cur_locals -= 1;
    }

    pub fn get_temp_count(&self) -> i32 {
        self.cur_locals
    }

    pub fn stack(&mut self, size: i32) {
        self.cur_stack += size;
        if self.cur_stack > self.max_stack {
            self.max_stack = self.cur_stack;
        }
    }

    pub fn scope(&mut self, delta: i32) {
        self.cur_scope += delta;
        if self.cur_scope > self.max_scope {
            self.max_scope = self.cur_scope;
        }
    }

    pub fn save_stack_depth(&mut self) {
        self.stack_depth_stack.push(self.cur_stack);
        self.scope_depth_stack.push(self.cur_scope);
    }

    pub fn restore_stack_depth(&mut self) {
        self.cur_stack = self.stack_depth_stack.pop().unwrap_or(0);
        self.cur_scope = self.scope_depth_stack.pop().unwrap_or(0);
    }

    /// `getIP()`.
    pub fn ip(&self) -> i32 {
        if self.has_code { self.code.len() as i32 } else { -1 }
    }

    /// `getRegisterOffset(cx)`.
    pub fn register_offset(&self, cx: &Cx) -> i32 {
        for i in (0..cx.scopes.len()).rev() {
            if let Some(b) = cx.o(cx.scopes[i]).builder
                && cx.b(b).has_register_offset()
            {
                return cx.b(b).reg_offset;
            }
        }
        -1
    }

    // ---------------------------------------------------------------- debug info

    pub fn set_origin(&mut self, origin: &str) {
        self.origin = Some(origin.to_string());
        if self.emit_debug_info {
            self.debug_info.debug_file = Some(origin.to_string());
            self.debug_info.debug_file_dirty = true;
        }
    }

    pub fn set_position(&mut self, ln_num: i32, col_pos: i32, pos: i32) {
        self.ln_num = ln_num;
        self.col_pos = col_pos;
        self.pos = pos;
        if self.emit_debug_info && pos > 0 && self.debug_info.debug_linenum != ln_num {
            self.debug_info.debug_linenum_dirty = true;
            self.debug_info.debug_linenum = ln_num;
        }
    }

    pub fn clear_position_info(&mut self) {
        if self.emit_debug_info {
            self.debug_info.debug_linenum_dirty = false;
            self.debug_info.debug_linenum = -1;
        }
    }

    /// `flushDebugInfo()`.
    pub fn flush_debug_info(&mut self) {
        if self.emit_debug_info
            && self.debug_info.debug_linenum_dirty
            && self.debug_info.debug_linenum > -1
            && self.has_code
            && !self.debug_info.suppress_debug_method
        {
            if self.debug_info.debug_file_dirty {
                let f = self.debug_info.debug_file.clone().unwrap_or_default();
                let index = self.utf8_str(&f);
                self.w_debug_file(index);
                self.debug_info.debug_file_dirty = false;
            }
            let l = self.debug_info.debug_linenum;
            self.w_debug_line(l);
            self.debug_info.debug_linenum_dirty = false;
        }
    }

    /// `DebugSlot(name, slot, linenum)`.
    pub fn debug_slot(&mut self, cx: &Cx, name: Sym, slot: i32, linenum: i32) {
        let index = self.utf8_sym(cx, name);
        self.w_debug_local(index, slot, if linenum < 0 { 0 } else { linenum });
    }

    /// `DefineSlotVariable`.
    pub fn define_slot_variable(&mut self, cx: &Cx, name: Sym, slot_index: i32) {
        if self.emit_debug_info {
            let l = self.debug_info.debug_linenum;
            self.debug_slot(cx, name, slot_index, l);
        }
    }

    /// The scripts' names (`package_infos`), in output order.
    pub fn script_names(&self) -> &[Sym] {
        &self.package_infos
    }

    /// `reorderMainScript()`.
    pub fn reorder_main_script(&mut self) {
        if !self.scripts.is_empty() {
            let s = self.scripts.remove(0);
            self.scripts.push(s);
            let p = self.package_infos.remove(0);
            self.package_infos.push(p);
        }
    }
}

/// `QName.equals` / `ParameterizedName.equals` (namespaces compare by identity). ASC's
/// ParameterizedName compares every type parameter with the other name's *second* one; `None`
/// where that index does not exist (Java throws).
pub fn qname_equals(a: &QName, b: &QName) -> Option<bool> {
    if a.ns != b.ns || a.name != b.name {
        return Some(false);
    }
    match (&a.params, &b.params) {
        (None, _) => Some(true),
        (Some(_), None) => Some(false),
        (Some(pa), Some(pb)) => {
            if pa.len() != pb.len() {
                return Some(false);
            }
            for p in pa {
                match qname_equals(p, pb.get(1)?) {
                    Some(true) => {}
                    other => return other,
                }
            }
            Some(true)
        }
    }
}
