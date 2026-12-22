//! ASC `Builder` and its subclasses (`embedding.avmplus.*Builder`, `ConfigurationBuilder`).
//!
//! Java overloads and overrides become one method per action that dispatches on the builder
//! kind. Methods with a single namespace (`ObjectValue ns`) and with a list (`Namespaces`)
//! behave differently in ASC (`defineName` keeps an existing name, `defineNames` overwrites),
//! so both forms are kept: `*_1` takes one namespace.

use super::cx::Cx;
use super::intern::Sym;
use super::runtime::{SLOT_Global__cv, get_binary_op, get_unary_op};
use super::world::*;

#[derive(Clone, Debug)]
pub enum BuilderKind {
    Global {
        is_in_package: bool,
    },
    Package,
    Class {
        basebui: Option<BuiId>,
        is_interface: bool,
        protected_namespace: Option<ObjId>,
        static_protected_namespace: Option<ObjId>,
    },
    Instance {
        has_ctor: bool,
        calls_super_ctor: bool,
        ctor_name: Option<Sym>,
        basebui: Option<BuiId>,
        can_early_bind: bool,
        interface_refs: Vec<RefId>,
    },
    Activation,
    Catch {
        has_parameter: bool,
    },
    Function,
    With,
    Import,
    Configuration,
}

impl BuilderKind {
    pub fn class(prot: ObjId, sprot: ObjId) -> BuilderKind {
        BuilderKind::Class { basebui: None, is_interface: false, protected_namespace: Some(prot), static_protected_namespace: Some(sprot) }
    }

    pub fn instance() -> BuilderKind {
        BuilderKind::Instance {
            has_ctor: false,
            calls_super_ctor: false,
            ctor_name: None,
            basebui: None,
            can_early_bind: true,
            interface_refs: Vec::new(),
        }
    }
}

/// ASC `Builder` fields.
#[derive(Clone, Debug)]
pub struct Builder {
    pub kind: BuilderKind,
    pub object_value: Option<ObjId>,
    pub context_id: i32,
    pub classname: Option<QName>,
    pub pkgname: Sym,
    pub var_offset: i32,
    pub method_offset: i32,
    pub method_count: i32,
    pub reg_offset: i32,
    pub temp_reg: i32,
    pub is_intrinsic: bool,
    pub is_dynamic: bool,
    pub is_final: bool,
    pub local_method_count: i32,
}

impl Builder {
    pub fn is_class(&self) -> bool {
        matches!(self.kind, BuilderKind::Class { .. })
    }
    pub fn is_instance(&self) -> bool {
        matches!(self.kind, BuilderKind::Instance { .. })
    }
    pub fn is_global(&self) -> bool {
        matches!(self.kind, BuilderKind::Global { .. })
    }
    /// `instanceof PackageBuilder` (GlobalBuilder extends PackageBuilder).
    pub fn is_package(&self) -> bool {
        matches!(self.kind, BuilderKind::Package | BuilderKind::Global { .. })
    }
    /// `instanceof ActivationBuilder` (CatchBuilder extends ActivationBuilder).
    pub fn is_activation(&self) -> bool {
        matches!(self.kind, BuilderKind::Activation | BuilderKind::Catch { .. })
    }
    pub fn is_catch(&self) -> bool {
        matches!(self.kind, BuilderKind::Catch { .. })
    }
    pub fn is_with(&self) -> bool {
        matches!(self.kind, BuilderKind::With)
    }
    pub fn has_register_offset(&self) -> bool {
        !matches!(self.kind, BuilderKind::Catch { .. } | BuilderKind::With)
    }
    pub fn basebui(&self) -> Option<BuiId> {
        match self.kind {
            BuilderKind::Class { basebui, .. } | BuilderKind::Instance { basebui, .. } => basebui,
            _ => None,
        }
    }
}

impl Cx {
    pub fn new_builder(&mut self, kind: BuilderKind, classname: Option<QName>) -> BuiId {
        let local_method_count = 0;
        self.buis.push(Builder {
            kind,
            object_value: None,
            context_id: 0,
            classname,
            pkgname: Sym::EMPTY,
            var_offset: 0,
            method_offset: 0,
            method_count: 0,
            reg_offset: 0,
            temp_reg: -1,
            is_intrinsic: false,
            is_dynamic: false,
            is_final: false,
            local_method_count,
        });
        BuiId(self.buis.len() as u32 - 1)
    }

    fn bui_of(&self, ob: ObjId) -> BuiId {
        self.o(ob).builder.expect("object without a builder")
    }

    /// Whether this builder or its base builder is intrinsic (class/instance builders).
    fn intrinsic_or_base(&self, b: BuiId) -> bool {
        let bb = self.b(b);
        bb.is_intrinsic || bb.basebui().map(|x| self.b(x).is_intrinsic).unwrap_or(false)
    }

    /// `Builder.build(cx, ob)`.
    pub fn builder_build(&mut self, b: BuiId, ob: ObjId) {
        let cid = self.context_id();
        {
            let bb = self.bm(b);
            bb.object_value = Some(ob);
            bb.context_id = cid;
        }
        match self.b(b).kind.clone() {
            BuilderKind::Global { .. } => self.global_build(b, ob),
            BuilderKind::Package | BuilderKind::Import => {
                {
                    let bb = self.bm(b);
                    bb.var_offset = 0;
                    bb.reg_offset = 1;
                }
                let g = self.new_builder(BuilderKind::Global { is_in_package: false }, None);
                self.builder_build(g, ob);
                // The temporary GlobalBuilder's build set ob's builder fields only on itself.
            }
            BuilderKind::Class { .. } => {
                let is_class_class = match &self.b(b).classname {
                    Some(q) => {
                        let q = q.clone();
                        self.qname_string(&q) == "Class"
                    }
                    None => false,
                };
                if is_class_class {
                    return;
                }
                {
                    let bb = self.bm(b);
                    bb.var_offset = 0;
                    bb.reg_offset = 1;
                }
                let pns = self.public_namespace();
                let nss = vec![pns];
                let pg = self.intern("prototype$get");
                let meth_id = self.bui_method(b, ob, pg, &nss, false);
                let proto = self.intern("prototype");
                self.explicit_get(ob, proto, &nss, None, true, false, -1, meth_id, -1);
                let ps = self.intern("prototype$set");
                self.bui_method(b, ob, ps, &nss, false);
            }
            BuilderKind::Instance { .. } | BuilderKind::Activation | BuilderKind::Catch { .. } => {
                let bb = self.bm(b);
                bb.var_offset = 0;
                bb.reg_offset = 1;
            }
            BuilderKind::Function | BuilderKind::With | BuilderKind::Configuration => {}
        }
    }

    fn global_build(&mut self, b: BuiId, ob: ObjId) {
        self.type_type();
        self.no_type();
        self.object_type();
        self.array_type();
        self.function_type();
        self.uint_type();
        self.string_type();
        self.number_type();
        self.double_type();
        if self.es4_numerics {
            self.decimal_type();
        }
        self.null_type();
        self.void_type();
        self.xml_type();
        self.xml_list_type();
        self.regexp_type();
        self.vector_type();
        self.vector_obj_type();
        if self.global_prototype.is_none() {
            let gp = self.alloc_obj(Obj::plain());
            self.global_prototype = Some(gp);
            self.init_global_object(b, gp);
        }
        let gp = self.global_prototype;
        self.om(ob).proto = gp;
        let cv = self.intern("_cv");
        let ins = self.st.internal_namespace;
        let nt = self.no_type();
        self.implicit_var_1(ob, cv, ins, Some(nt), SLOT_Global__cv, -1, -1);
        let bb = self.bm(b);
        bb.var_offset = 0;
        bb.reg_offset = 1;
    }

    fn init_global_object(&mut self, b: BuiId, ob: ObjId) {
        use super::runtime::*;
        let bt = self.boolean_type();
        let nt = self.no_type();
        let st = self.string_type();
        let it = self.int_type();
        let ut = self.uint_type();
        let dt = self.double_type();
        let vt = self.void_type();
        let es4 = self.es4_numerics;
        let mt = self.decimal_type_cached();
        let _ = b;
        self.unary_operator(ob, bt, CALL_THIS_UNARY, SLOT_Global_DeleteOp);
        self.unary_operator(ob, nt, CALL_UNARY, SLOT_Global_VoidOp);
        self.unary_operator(ob, st, CALL_UNARY, SLOT_Global_TypeofOp);
        self.unary_overload(ob, SLOT_Global_TypeofOp, st, bt, CALL_EMPTY, SLOT_Global_TypeofOp_B);
        self.unary_overload(ob, SLOT_Global_TypeofOp, st, it, CALL_EMPTY, SLOT_Global_TypeofOp_I);
        self.unary_overload(ob, SLOT_Global_TypeofOp, st, ut, CALL_EMPTY, SLOT_Global_TypeofOp_U);
        self.unary_overload(ob, SLOT_Global_TypeofOp, st, dt, CALL_EMPTY, SLOT_Global_TypeofOp_D);
        if es4 && let Some(m) = mt {
            self.unary_overload(ob, SLOT_Global_TypeofOp, st, m, CALL_EMPTY, SLOT_Global_TypeofOp_M);
        }
        self.unary_overload(ob, SLOT_Global_TypeofOp, st, st, CALL_EMPTY, SLOT_Global_TypeofOp_S);
        self.unary_overload(ob, SLOT_Global_TypeofOp, st, vt, CALL_EMPTY, SLOT_Global_TypeofOp_U);
        self.unary_operator(ob, dt, CALL_UNARY, SLOT_Global_IncrementOp);
        self.unary_overload(ob, SLOT_Global_IncrementOp, it, it, CALL_EMPTY, SLOT_Global_IncrementOp_I);
        if es4 && let Some(m) = mt {
            self.unary_overload(ob, SLOT_Global_IncrementOp, m, m, CALL_EMPTY, SLOT_Global_IncrementOp);
        }
        self.unary_operator(ob, dt, CALL_UNARY, SLOT_Global_IncrementLocalOp);
        self.unary_overload(ob, SLOT_Global_IncrementLocalOp, it, it, CALL_EMPTY, SLOT_Global_IncrementLocalOp_I);
        if es4 && let Some(m) = mt {
            self.unary_overload(ob, SLOT_Global_IncrementLocalOp, m, m, CALL_EMPTY, SLOT_Global_IncrementLocalOp);
        }
        self.unary_operator(ob, dt, CALL_UNARY, SLOT_Global_DecrementOp);
        if es4 && let Some(m) = mt {
            self.unary_overload(ob, SLOT_Global_DecrementOp, m, m, CALL_EMPTY, SLOT_Global_DecrementOp);
        }
        self.unary_overload(ob, SLOT_Global_DecrementOp, it, it, CALL_EMPTY, SLOT_Global_DecrementOp_I);
        self.unary_operator(ob, dt, CALL_UNARY, SLOT_Global_DecrementLocalOp);
        self.unary_overload(ob, SLOT_Global_DecrementLocalOp, it, it, CALL_EMPTY, SLOT_Global_DecrementLocalOp_I);
        self.unary_operator(ob, dt, CALL_UNARY, SLOT_Global_UnaryPlusOp);
        if es4 && let Some(m) = mt {
            self.unary_overload(ob, SLOT_Global_UnaryPlusOp, m, m, CALL_UNARY, SLOT_Global_UnaryPlusOp_M);
        }
        self.unary_overload(ob, SLOT_Global_UnaryPlusOp, it, it, CALL_UNARY, SLOT_Global_UnaryPlusOp_I);
        self.binary_operator(ob, nt, SLOT_Global_BinaryPlusOp);
        self.unary_operator(ob, dt, CALL_UNARY, SLOT_Global_UnaryMinusOp);
        if es4 && let Some(m) = mt {
            self.unary_overload(ob, SLOT_Global_UnaryMinusOp, m, m, CALL_UNARY, SLOT_Global_UnaryMinusOp);
        }
        self.unary_overload(ob, SLOT_Global_UnaryMinusOp, it, it, CALL_UNARY, SLOT_Global_UnaryMinusOp_I);
        self.binary_operator(ob, dt, SLOT_Global_BinaryMinusOp);
        if es4 && let Some(m) = mt {
            self.binary_overload(ob, SLOT_Global_BinaryMinusOp, m, m, m, SLOT_Global_BinaryMinusOp);
        }
        self.unary_operator(ob, it, CALL_UNARY, SLOT_Global_BitwiseNotOp);
        self.unary_overload(ob, SLOT_Global_BitwiseNotOp, it, it, CALL_UNARY, SLOT_Global_BitwiseNotOp_I);
        self.unary_operator(ob, bt, CALL_UNARY, SLOT_Global_LogicalNotOp);
        self.unary_overload(ob, SLOT_Global_LogicalNotOp, bt, bt, CALL_UNARY, SLOT_Global_LogicalNotOp_B);
        self.unary_overload(ob, SLOT_Global_LogicalNotOp, bt, it, CALL_UNARY, SLOT_Global_LogicalNotOp_I);
        self.binary_operator(ob, dt, SLOT_Global_MultiplyOp);
        if es4 && let Some(m) = mt {
            self.binary_overload(ob, SLOT_Global_MultiplyOp, m, m, m, SLOT_Global_MultiplyOp);
        }
        self.binary_operator(ob, dt, SLOT_Global_DivideOp);
        if es4 && let Some(m) = mt {
            self.binary_overload(ob, SLOT_Global_DivideOp, m, m, m, SLOT_Global_DivideOp);
        }
        self.binary_operator(ob, dt, SLOT_Global_ModulusOp);
        if es4 && let Some(m) = mt {
            self.binary_overload(ob, SLOT_Global_ModulusOp, m, m, m, SLOT_Global_ModulusOp);
        }
        self.binary_operator(ob, it, SLOT_Global_LeftShiftOp);
        self.binary_overload(ob, SLOT_Global_LeftShiftOp, it, it, it, SLOT_Global_LeftShiftOp_II);
        self.binary_operator(ob, it, SLOT_Global_RightShiftOp);
        self.binary_overload(ob, SLOT_Global_RightShiftOp, it, it, it, SLOT_Global_RightShiftOp_II);
        self.binary_operator(ob, ut, SLOT_Global_UnsignedRightShiftOp);
        self.binary_overload(ob, SLOT_Global_UnsignedRightShiftOp, it, it, it, SLOT_Global_UnsignedRightShiftOp_II);
        self.binary_operator(ob, bt, SLOT_Global_LessThanOp);
        self.binary_operator(ob, bt, SLOT_Global_GreaterThanOp);
        self.binary_operator(ob, bt, SLOT_Global_LessThanOrEqualOp);
        self.binary_operator(ob, bt, SLOT_Global_GreaterThanOrEqualOp);
        self.binary_operator(ob, bt, SLOT_Global_InstanceofOp);
        self.binary_operator(ob, bt, SLOT_Global_InOp);
        self.binary_operator(ob, bt, SLOT_Global_IsOp);
        self.binary_operator(ob, bt, SLOT_Global_IsLateOp);
        self.binary_operator(ob, bt, SLOT_Global_EqualsOp);
        self.binary_overload(ob, SLOT_Global_EqualsOp, bt, it, it, SLOT_Global_EqualsOp_II);
        self.binary_operator(ob, bt, SLOT_Global_NotEqualsOp);
        self.binary_overload(ob, SLOT_Global_NotEqualsOp, bt, it, it, SLOT_Global_NotEqualsOp_II);
        self.binary_operator(ob, bt, SLOT_Global_StrictEqualsOp);
        self.binary_overload(ob, SLOT_Global_StrictEqualsOp, bt, it, it, SLOT_Global_StrictEqualsOp_II);
        self.binary_operator(ob, bt, SLOT_Global_StrictNotEqualsOp);
        self.binary_overload(ob, SLOT_Global_StrictNotEqualsOp, bt, it, it, SLOT_Global_StrictNotEqualsOp_II);
        self.binary_operator(ob, it, SLOT_Global_BitwiseAndOp);
        self.binary_overload(ob, SLOT_Global_BitwiseAndOp, it, it, it, SLOT_Global_BitwiseAndOp_II);
        self.binary_operator(ob, it, SLOT_Global_BitwiseXorOp);
        self.binary_overload(ob, SLOT_Global_BitwiseXorOp, it, it, it, SLOT_Global_BitwiseXorOp_II);
        self.binary_operator(ob, it, SLOT_Global_BitwiseOrOp);
        self.binary_overload(ob, SLOT_Global_BitwiseOrOp, it, it, it, SLOT_Global_BitwiseOrOp_II);
        self.binary_operator(ob, nt, SLOT_Global_LogicalAndOp);
        self.binary_overload(ob, SLOT_Global_LogicalAndOp, it, it, it, SLOT_Global_LogicalAndOp_II);
        self.binary_operator(ob, nt, SLOT_Global_LogicalOrOp);
        self.binary_overload(ob, SLOT_Global_LogicalOrOp, it, it, it, SLOT_Global_LogicalOrOp_II);
        self.binary_operator(ob, nt, SLOT_Global_AsOp);
        self.binary_operator(ob, nt, SLOT_Global_AsLateOp);

        // ExplicitGet on a plain object with no builder goes to Builder.ExplicitGet(ObjectValue).
        let pns = self.public_namespace();
        let values: [(&str, ObjId); 9] = [
            ("public", pns),
            ("intrinsic", self.st.intrinsic_attribute),
            ("native", self.st.native_attribute),
            ("static", self.st.static_attribute),
            ("dynamic", self.st.dynamic_attribute),
            ("final", self.st.final_attribute),
            ("virtual", self.st.virtual_attribute),
            ("override", self.st.override_attribute),
            ("void", vt),
        ];
        for (name, v) in values {
            let n = self.intern(name);
            let slot_id = self.base_explicit_get_1(ob, n, pns, Some(nt), true, false, -1, -1, -1);
            if let Some(s) = self.get_slot(ob, slot_id) {
                self.sm(s).set_value(Some(Value::Obj(v)));
            }
        }
    }

    fn check_slot_index(&self, _a: i32, _b: i32) {}

    pub fn unary_operator(&mut self, ob: ObjId, ty: ObjId, call_seq: i32, slot_id: i32) {
        self.push_expected_slot_id(slot_id);
        let id = self.add_method_slot(ob, Some(ty));
        self.check_slot_index(slot_id, id);
        if let Some(s) = self.get_slot(ob, slot_id) {
            self.sm(s).attrs(call_seq, get_unary_op(slot_id));
        }
    }

    pub fn unary_overload(&mut self, ob: ObjId, slot_id: i32, ty: ObjId, opd: ObjId, call_seq: i32, over_id: i32) {
        self.push_expected_slot_id(over_id);
        self.add_slot_overload1(ob, slot_id, Some(ty), opd);
        if let Some(s) = self.get_slot(ob, over_id) {
            self.sm(s).attrs(call_seq, get_unary_op(over_id));
        }
    }

    pub fn binary_operator(&mut self, ob: ObjId, ty: ObjId, slot_id: i32) {
        self.push_expected_slot_id(slot_id);
        self.add_method_slot(ob, Some(ty));
        if let Some(s) = self.get_slot(ob, slot_id) {
            self.sm(s).attrs(CALL_BINARY, get_binary_op(slot_id));
        }
    }

    pub fn binary_overload(&mut self, ob: ObjId, slot_id: i32, ty: ObjId, lhs: ObjId, rhs: ObjId, over_id: i32) {
        self.push_expected_slot_id(over_id);
        self.add_slot_overload2(ob, slot_id, Some(ty), lhs, rhs);
        if let Some(s) = self.get_slot(ob, over_id) {
            self.sm(s).attrs(CALL_BINARY, get_binary_op(over_id));
        }
    }

    fn slot_of(&self, ob: ObjId, id: i32) -> SlotIdx {
        self.get_slot(ob, id).expect("slot just added")
    }

    // ---------------------------------------------------------------- Name

    /// `Builder.Name(cx, kind, name, qualifier)`.
    pub fn bui_name(&mut self, b: BuiId, kind: i32, name: Sym, qualifier: ObjId) {
        if matches!(self.b(b).kind, BuilderKind::Import) {
            return;
        }
        let ty = names_type_from_kind(kind);
        if ty == METHOD_NAMES || ty == VAR_NAMES {
            return;
        }
        if let Some(ov) = self.b(b).object_value {
            self.names_put_mask(ov, name, qualifier, ty);
        }
    }

    // ---------------------------------------------------------------- Variable / Method

    /// `Builder.Variable(cx, ob)` with overrides.
    pub fn bui_variable(&mut self, ob: ObjId) -> i32 {
        let b = self.bui_of(ob);
        let intrinsic = self.b(b).is_intrinsic;
        match self.b(b).kind {
            BuilderKind::Package | BuilderKind::Global { .. } | BuilderKind::Class { .. } | BuilderKind::Import if intrinsic => -1,
            BuilderKind::Instance { .. } if intrinsic => 0,
            _ => self.add_var(ob),
        }
    }

    /// The five-argument `Method(cx, ob, name, namespaces, is_intrinsic)` with its overrides.
    /// Package and Global builders only override the four-argument form, so this reaches
    /// `Builder.Method` (the emitter's method ids) for them.
    pub fn bui_method(&mut self, b: BuiId, ob: ObjId, name: Sym, nss: &[ObjId], is_intrinsic: bool) -> i32 {
        let _ = ob;
        match self.b(b).kind {
            BuilderKind::Class { .. } | BuilderKind::Activation | BuilderKind::Catch { .. } => {
                if self.b(b).is_intrinsic || is_intrinsic {
                    return -1;
                }
                self.get_method_id(b, name, nss)
            }
            BuilderKind::Instance { .. } => {
                if self.b(b).is_intrinsic || is_intrinsic {
                    return -1;
                }
                let method_id = self.get_method_id(b, name, nss);
                let bb = self.bm(b);
                if method_id > bb.method_count {
                    bb.method_count = method_id;
                }
                bb.method_offset + method_id
            }
            BuilderKind::Import => {
                if self.b(b).is_intrinsic {
                    return -1;
                }
                0
            }
            _ => {
                if self.b(b).is_intrinsic || is_intrinsic {
                    return -1;
                }
                self.emitter_get_method_id(name)
            }
        }
    }

    /// The four-argument `Method(cx, ob, name, namespaces)` (Package/Global builders).
    pub fn bui_method4(&mut self, b: BuiId, ob: ObjId, name: Sym, nss: &[ObjId]) -> i32 {
        match self.b(b).kind {
            BuilderKind::Global { is_in_package: false } | BuilderKind::Global { is_in_package: true } | BuilderKind::Package => {
                self.get_method_id(b, name, nss)
            }
            _ => self.bui_method(b, ob, name, nss, false),
        }
    }

    /// `ActionBlockEmitter.GetMethodId`.
    pub fn emitter_get_method_id(&mut self, name: Sym) -> i32 {
        let names = &mut self.emitter_method_names[self.emitter];
        for (i, &n) in names.iter().enumerate() {
            if n == name {
                return i as i32 + 1;
            }
        }
        names.push(name);
        names.len() as i32
    }

    /// `Builder.GetMethodId`.
    pub fn get_method_id(&mut self, b: BuiId, name: Sym, nss: &[ObjId]) -> i32 {
        if let Some(ov) = self.b(b).object_value
            && self.o(ov).names.is_some()
        {
            for &ns in nss {
                let slot_id = self.get_slot_index(ov, K_GET, name, Some(ns));
                if slot_id > 0
                    && let Some(s) = self.get_slot(ov, slot_id)
                {
                    let s = self.s(s);
                    if s.method_id() != -1 && s.declared_by == Some(ov) {
                        return s.method_id();
                    }
                }
            }
        }
        let bb = self.bm(b);
        bb.local_method_count += 1;
        bb.local_method_count
    }

    // ---------------------------------------------------------------- base Builder actions

    #[allow(clippy::too_many_arguments)]
    pub fn base_explicit_get_1(
        &mut self,
        ob: ObjId,
        name: Sym,
        ns: ObjId,
        ty: Option<ObjId>,
        _is_final: bool,
        _is_override: bool,
        expected: i32,
        method_id: i32,
        _var_id: i32,
    ) -> i32 {
        let slot_id = self.add_method_slot(ob, ty);
        self.check_slot_index(expected, slot_id);
        self.define_name(ob, K_GET, name, ns, slot_id);
        let s = self.slot_of(ob, slot_id);
        self.sm(s).attrs(CALL_THIS_METHOD, method_id);
        slot_id
    }

    #[allow(clippy::too_many_arguments)]
    fn base_explicit_get(
        &mut self,
        ob: ObjId,
        name: Sym,
        nss: &[ObjId],
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
    ) -> i32 {
        let slot_id = self.add_method_slot(ob, ty);
        self.check_slot_index(expected, slot_id);
        self.define_names(ob, K_GET, name, nss, slot_id);
        let s = self.slot_of(ob, slot_id);
        let sl = self.sm(s);
        sl.attrs(CALL_THIS_METHOD, method_id);
        sl.set_final(is_final);
        sl.set_override(is_override);
        slot_id
    }

    #[allow(clippy::too_many_arguments)]
    fn base_explicit_set_1(
        &mut self,
        ob: ObjId,
        name: Sym,
        ns: ObjId,
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
    ) -> i32 {
        let slot_id = self.add_method_slot(ob, ty);
        self.check_slot_index(expected, slot_id);
        self.define_name(ob, K_SET, name, ns, slot_id);
        let s = self.slot_of(ob, slot_id);
        let sl = self.sm(s);
        sl.attrs(CALL_THIS_METHOD, method_id);
        sl.set_final(is_final);
        sl.set_override(is_override);
        slot_id
    }

    #[allow(clippy::too_many_arguments)]
    fn base_explicit_set(
        &mut self,
        ob: ObjId,
        name: Sym,
        nss: &[ObjId],
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
    ) -> i32 {
        let slot_id = self.add_method_slot(ob, ty);
        self.check_slot_index(expected, slot_id);
        self.define_names(ob, K_SET, name, nss, slot_id);
        let s = self.slot_of(ob, slot_id);
        let sl = self.sm(s);
        sl.attrs(CALL_THIS_METHOD, method_id);
        sl.set_final(is_final);
        sl.set_override(is_override);
        slot_id
    }

    #[allow(clippy::too_many_arguments)]
    fn base_explicit_var_1(
        &mut self,
        b: BuiId,
        ob: ObjId,
        name: Sym,
        ns: ObjId,
        ty: Option<ObjId>,
        expected: i32,
        method_id: i32,
        var_id: i32,
    ) -> i32 {
        let slot_id = self.add_variable_slot(ob, ty, var_id);
        let s = self.slot_of(ob, slot_id);
        if let Some(t) = ty {
            let ti = self.default_type_info(t);
            self.sm(s).add_type(ti);
        }
        self.check_slot_index(expected, slot_id);
        self.define_name(ob, K_GET, name, ns, slot_id);
        self.define_name(ob, K_SET, name, ns, slot_id);
        self.sm(s).attrs(CALL_THIS_METHOD, method_id);
        if var_id >= 0 {
            self.bui_name(b, K_VAR, name, ns);
        }
        slot_id
    }

    #[allow(clippy::too_many_arguments)]
    fn base_explicit_var(
        &mut self,
        b: BuiId,
        ob: ObjId,
        name: Sym,
        nss: &[ObjId],
        ty: Option<ObjId>,
        expected: i32,
        method_id: i32,
        var_id: i32,
    ) -> i32 {
        let slot_id = self.add_variable_slot(ob, ty, var_id);
        let s = self.slot_of(ob, slot_id);
        if let Some(t) = ty {
            let ti = self.default_type_info(t);
            self.sm(s).add_type(ti);
        }
        self.check_slot_index(expected, slot_id);
        self.define_names(ob, K_GET, name, nss, slot_id);
        self.define_names(ob, K_SET, name, nss, slot_id);
        self.sm(s).attrs(CALL_THIS_METHOD, method_id);
        if var_id >= 0 {
            for &n in nss {
                self.bui_name(b, K_VAR, name, n);
            }
        }
        slot_id
    }

    #[allow(clippy::too_many_arguments)]
    fn base_explicit_call_1(
        &mut self,
        b: BuiId,
        ob: ObjId,
        name: Sym,
        ns: ObjId,
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
    ) -> i32 {
        let ft = if self.use_static_semantics { Some(self.function_type()) } else { ty };
        let slot_id = self.add_method_slot(ob, ft);
        self.check_slot_index(expected, slot_id);
        self.define_name(ob, K_EMPTY, name, ns, slot_id);
        let s = self.slot_of(ob, slot_id);
        let sl = self.sm(s);
        sl.attrs(CALL_THIS_METHOD, method_id);
        sl.set_final(is_final);
        sl.set_override(is_override);
        sl.set_getter(false);
        self.bui_name(b, K_EMPTY, name, ns);
        slot_id
    }

    #[allow(clippy::too_many_arguments)]
    fn base_explicit_call(
        &mut self,
        b: BuiId,
        ob: ObjId,
        name: Sym,
        nss: &[ObjId],
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
    ) -> i32 {
        let ft = if self.use_static_semantics { Some(self.function_type()) } else { ty };
        let slot_id = self.add_method_slot(ob, ft);
        self.check_slot_index(expected, slot_id);
        self.define_names(ob, K_GET, name, nss, slot_id);
        let s = self.slot_of(ob, slot_id);
        let sl = self.sm(s);
        sl.attrs(CALL_THIS_METHOD, method_id);
        sl.set_final(is_final);
        sl.set_override(is_override);
        sl.set_getter(false);
        if method_id >= 0 {
            for &n in nss {
                self.bui_name(b, K_EMPTY, name, n);
            }
        }
        slot_id
    }

    /// Clear the method id / var index of a slot made by an intrinsic class or instance builder.
    fn erase_if_intrinsic(&mut self, b: BuiId, s: SlotIdx, method: bool) {
        if self.intrinsic_or_base(b) {
            if method {
                self.sm(s).set_method_id(-1);
            } else {
                self.sm(s).set_var_index(-1);
            }
        }
    }

    fn import_base_node(&mut self, b: BuiId, s: SlotIdx) {
        // ImportBuilder sets a synthesized member expression as the base node; ASC only
        // checks it for null ("only count the non-imported bindings").
        let _ = b;
        let marker = as3c_syntax::NodeId(u32::MAX);
        self.sm(s).base_node = Some(marker);
    }

    // ---------------------------------------------------------------- dispatched actions

    /// `ExplicitGet(cx, ob, name, Namespaces, type, is_final, is_override, expected, method_id, var_id)`.
    #[allow(clippy::too_many_arguments)]
    pub fn explicit_get(
        &mut self,
        ob: ObjId,
        name: Sym,
        nss: &[ObjId],
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
        _var_id: i32,
    ) -> i32 {
        let b = self.bui_of(ob);
        match self.b(b).kind {
            BuilderKind::Class { .. } | BuilderKind::Instance { .. } => {
                let slot_id = self.base_explicit_get(ob, name, nss, ty, is_final, is_override, expected, method_id);
                let s = self.slot_of(ob, slot_id);
                self.erase_if_intrinsic(b, s, true);
                for &n in nss {
                    self.bui_name(b, K_GET, name, n);
                }
                slot_id
            }
            BuilderKind::Import => {
                let slot_id = self.base_explicit_get(ob, name, nss, ty, is_final, is_override, -1, -1);
                let s = self.slot_of(ob, slot_id);
                self.import_base_node(b, s);
                slot_id
            }
            _ => self.base_explicit_get(ob, name, nss, ty, is_final, is_override, expected, method_id),
        }
    }

    /// `ExplicitSet` with one namespace.
    #[allow(clippy::too_many_arguments)]
    pub fn explicit_set_1(
        &mut self,
        ob: ObjId,
        name: Sym,
        ns: ObjId,
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
    ) -> i32 {
        let b = self.bui_of(ob);
        match self.b(b).kind {
            BuilderKind::Class { .. } | BuilderKind::Instance { .. } => {
                let slot_id = self.base_explicit_set_1(ob, name, ns, ty, is_final, is_override, expected, method_id);
                let s = self.slot_of(ob, slot_id);
                self.erase_if_intrinsic(b, s, true);
                self.bui_name(b, K_SET, name, ns);
                slot_id
            }
            _ => self.base_explicit_set_1(ob, name, ns, ty, is_final, is_override, expected, method_id),
        }
    }

    /// `ExplicitSet` with a namespace list.
    #[allow(clippy::too_many_arguments)]
    pub fn explicit_set(
        &mut self,
        ob: ObjId,
        name: Sym,
        nss: &[ObjId],
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
    ) -> i32 {
        let b = self.bui_of(ob);
        match self.b(b).kind {
            BuilderKind::Class { .. } | BuilderKind::Instance { .. } => {
                let slot_id = self.base_explicit_set(ob, name, nss, ty, is_final, is_override, expected, method_id);
                let s = self.slot_of(ob, slot_id);
                self.erase_if_intrinsic(b, s, true);
                for &n in nss {
                    self.bui_name(b, K_SET, name, n);
                }
                slot_id
            }
            BuilderKind::Import => {
                let slot_id = self.base_explicit_set(ob, name, nss, ty, is_final, is_override, -1, -1);
                let s = self.slot_of(ob, slot_id);
                self.import_base_node(b, s);
                slot_id
            }
            _ => self.base_explicit_set(ob, name, nss, ty, is_final, is_override, expected, method_id),
        }
    }

    /// `ExplicitVar` with one namespace.
    #[allow(clippy::too_many_arguments)]
    pub fn explicit_var_1(&mut self, ob: ObjId, name: Sym, ns: ObjId, ty: Option<ObjId>, expected: i32, method_id: i32, var_id: i32) -> i32 {
        let b = self.bui_of(ob);
        match self.b(b).kind {
            BuilderKind::Class { .. } => {
                let slot_id = self.add_variable_slot(ob, ty, var_id);
                let s = self.slot_of(ob, slot_id);
                if let Some(t) = ty {
                    let ti = self.default_type_info(t);
                    self.sm(s).add_type(ti);
                }
                self.define_name(ob, K_GET, name, ns, slot_id);
                self.sm(s).attrs(CALL_THIS_METHOD, method_id);
                self.erase_if_intrinsic(b, s, false);
                self.bui_name(b, K_VAR, name, ns);
                slot_id
            }
            BuilderKind::Instance { .. } => {
                let slot_id = self.add_variable_slot(ob, ty, var_id);
                let s = self.slot_of(ob, slot_id);
                if let Some(t) = ty {
                    let ti = self.default_type_info(t);
                    self.sm(s).add_type(ti);
                }
                self.define_name(ob, K_GET, name, ns, slot_id);
                self.define_name(ob, K_SET, name, ns, slot_id);
                self.sm(s).attrs(CALL_THIS_METHOD, method_id);
                self.erase_if_intrinsic(b, s, false);
                self.bui_name(b, K_VAR, name, ns);
                slot_id
            }
            _ => self.base_explicit_var_1(b, ob, name, ns, ty, expected, method_id, var_id),
        }
    }

    /// `ExplicitVar` with a namespace list.
    #[allow(clippy::too_many_arguments)]
    pub fn explicit_var(&mut self, ob: ObjId, name: Sym, nss: &[ObjId], ty: Option<ObjId>, expected: i32, method_id: i32, var_id: i32) -> i32 {
        let b = self.bui_of(ob);
        match self.b(b).kind {
            BuilderKind::Class { .. } | BuilderKind::Instance { .. } => {
                let slot_id = self.add_variable_slot(ob, ty, var_id);
                let s = self.slot_of(ob, slot_id);
                if let Some(t) = ty {
                    let ti = self.default_type_info(t);
                    self.sm(s).add_type(ti);
                }
                self.define_names(ob, K_GET, name, nss, slot_id);
                self.define_names(ob, K_SET, name, nss, slot_id);
                self.sm(s).attrs(CALL_THIS_METHOD, method_id);
                self.erase_if_intrinsic(b, s, false);
                for &n in nss {
                    self.bui_name(b, K_VAR, name, n);
                }
                slot_id
            }
            BuilderKind::Import => {
                let slot_id = self.base_explicit_var(b, ob, name, nss, ty, expected, -1, -1);
                let s = self.slot_of(ob, slot_id);
                if let Some(t) = ty {
                    let ti = self.default_type_info(t);
                    self.sm(s).add_type(ti);
                }
                self.import_base_node(b, s);
                slot_id
            }
            _ => self.base_explicit_var(b, ob, name, nss, ty, expected, method_id, var_id),
        }
    }

    /// `ImplicitVar` (one namespace; never overridden).
    #[allow(clippy::too_many_arguments)]
    pub fn implicit_var_1(&mut self, ob: ObjId, name: Sym, ns: ObjId, ty: Option<ObjId>, expected: i32, method_id: i32, var_id: i32) -> i32 {
        self.push_expected_slot_id(expected);
        let slot_id = self.add_variable_slot(ob, ty, var_id);
        self.check_slot_index(expected, slot_id);
        self.define_name(ob, K_GET, name, ns, slot_id);
        self.define_name(ob, K_SET, name, ns, slot_id);
        let s = self.slot_of(ob, slot_id);
        self.sm(s).attrs(CALL_THIS_METHOD, method_id);
        slot_id
    }

    /// `ImplicitCall` (never overridden in effect).
    pub fn implicit_call(&mut self, ob: ObjId, slot_id: i32, ty: Option<ObjId>, call_seq: i32, method_id: i32, expected: i32) {
        self.push_expected_slot_id(expected);
        let implied = self.add_slot_implicit(ob, slot_id, K_EMPTY, ty);
        self.check_slot_index(expected, implied);
        let s = self.slot_of(ob, implied);
        self.sm(s).attrs(call_seq, method_id);
        self.sm(s).set_getter(false);
    }

    /// `ImplicitConstruct`.
    pub fn implicit_construct(&mut self, ob: ObjId, slot_id: i32, ty: Option<ObjId>, call_seq: i32, method_id: i32, expected: i32) {
        let implied = self.add_slot_implicit(ob, slot_id, K_NEW, ty);
        self.check_slot_index(expected, implied);
        let s = self.slot_of(ob, implied);
        self.sm(s).attrs(call_seq, method_id);
        self.sm(s).set_getter(false);
    }

    /// `ExplicitCall` with one namespace.
    #[allow(clippy::too_many_arguments)]
    pub fn explicit_call_1(
        &mut self,
        ob: ObjId,
        name: Sym,
        ns: ObjId,
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
        var_id: i32,
    ) -> i32 {
        let b = self.bui_of(ob);
        match self.b(b).kind {
            BuilderKind::Instance { .. } => {
                let ft = self.function_type();
                let slot_id = self.base_explicit_get_1(ob, name, ns, Some(ft), is_final, is_override, expected, method_id, var_id);
                let s = self.slot_of(ob, slot_id);
                self.sm(s).set_getter(false);
                let implied = self.add_slot_implicit(ob, slot_id, K_EMPTY, ty);
                let is = self.slot_of(ob, implied);
                self.sm(is).set_dispatch_kind(if is_final { DISPATCH_FINAL } else { DISPATCH_VIRTUAL });
                self.sm(is).attrs(CALL_THIS_METHOD, method_id);
                self.sm(is).set_final(is_final);
                self.sm(is).set_override(is_override);
                let mn = self.temp_method_name(b, name);
                self.sm(is).set_method_name(mn);
                self.erase_if_intrinsic(b, is, true);
                self.bui_name(b, K_EMPTY, name, ns);
                slot_id
            }
            _ => self.base_explicit_call_1(b, ob, name, ns, ty, is_final, is_override, expected, method_id),
        }
    }

    fn temp_method_name(&mut self, b: BuiId, name: Sym) -> Sym {
        let cn = match self.b(b).classname.clone() {
            Some(q) => self.qname_string(&q),
            None => "null".to_string(),
        };
        let s = format!("temp${}${}", cn, self.str(name));
        self.intern(&s)
    }

    fn class_method_name(&mut self, b: BuiId, name: Sym) -> Sym {
        let cn = match self.b(b).classname.clone() {
            Some(q) => self.qname_string(&q),
            None => "null".to_string(),
        };
        let s = format!("{}${}", cn, self.str(name));
        self.intern(&s)
    }

    /// `ExplicitCall` with a namespace list.
    #[allow(clippy::too_many_arguments)]
    pub fn explicit_call(
        &mut self,
        ob: ObjId,
        name: Sym,
        nss: &[ObjId],
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
        var_id: i32,
    ) -> i32 {
        let b = self.bui_of(ob);
        match self.b(b).kind.clone() {
            BuilderKind::Global { is_in_package } => {
                if is_in_package {
                    self.package_explicit_call(b, ob, name, nss, ty, is_final, is_override, expected, method_id, var_id)
                } else {
                    let mut var_id = var_id;
                    if method_id >= 0 || var_id >= 0 {
                        var_id = self.bui_variable(ob);
                    }
                    let slot_id = self.explicit_var(ob, name, nss, ty, expected, -1, var_id);
                    if self.use_static_semantics {
                        self.implicit_call(ob, slot_id, ty, CALL_METHOD, -1, -1);
                        let nt = self.no_type();
                        self.implicit_construct(ob, slot_id, Some(nt), CALL_METHOD, -1, -1);
                        let s = self.slot_of(ob, slot_id);
                        self.sm(s).set_const(true);
                        let ft = self.function_type();
                        let fti = self.default_type_info(ft);
                        self.sm(s).set_type(Some(fti));
                    }
                    slot_id
                }
            }
            BuilderKind::Package => self.package_explicit_call(b, ob, name, nss, ty, is_final, is_override, expected, method_id, var_id),
            BuilderKind::Class { .. } => {
                let ft = self.function_type();
                let slot_id = self.base_explicit_get(ob, name, nss, Some(ft), true, false, expected, method_id);
                let s = self.slot_of(ob, slot_id);
                self.sm(s).set_getter(false);
                let implied = self.add_slot_implicit(ob, slot_id, K_EMPTY, ty);
                let is = self.slot_of(ob, implied);
                self.sm(is).attrs(CALL_THIS_METHOD, method_id);
                self.sm(is).set_final(is_final);
                self.sm(is).set_override(is_override);
                let mn = self.class_method_name(b, name);
                self.sm(is).set_method_name(mn);
                self.sm(is).set_getter(false);
                self.erase_if_intrinsic(b, is, true);
                for &n in nss {
                    self.bui_name(b, K_EMPTY, name, n);
                }
                slot_id
            }
            BuilderKind::Instance { .. } => {
                let ft = self.function_type();
                let slot_id = self.base_explicit_get(ob, name, nss, Some(ft), is_final, is_override, expected, method_id);
                let s = self.slot_of(ob, slot_id);
                self.sm(s).set_getter(false);
                let implied = self.add_slot_implicit(ob, slot_id, K_EMPTY, ty);
                let is = self.slot_of(ob, implied);
                self.sm(is).set_dispatch_kind(if is_final { DISPATCH_FINAL } else { DISPATCH_VIRTUAL });
                self.sm(is).attrs(CALL_THIS_METHOD, method_id);
                self.sm(is).set_final(is_final);
                self.sm(is).set_override(is_override);
                let mn = self.temp_method_name(b, name);
                self.sm(is).set_method_name(mn);
                self.sm(is).set_getter(false);
                self.erase_if_intrinsic(b, is, true);
                for &n in nss {
                    self.bui_name(b, K_EMPTY, name, n);
                }
                slot_id
            }
            BuilderKind::Activation | BuilderKind::Catch { .. } => {
                let mut var_id = var_id;
                if method_id >= 0 || var_id < 0 {
                    var_id = self.bui_variable(ob);
                }
                let ft = if self.use_static_semantics { Some(self.function_type()) } else { ty };
                self.base_explicit_var(b, ob, name, nss, ft, expected, -1, var_id)
            }
            BuilderKind::Import => {
                let ft = if self.use_static_semantics { Some(self.function_type()) } else { ty };
                let slot_id = self.base_explicit_call(b, ob, name, nss, ft, is_final, is_override, -1, -1);
                let s = self.slot_of(ob, slot_id);
                if self.use_static_semantics {
                    self.sm(s).set_const(true);
                }
                self.import_base_node(b, s);
                slot_id
            }
            _ => self.base_explicit_call(b, ob, name, nss, ty, is_final, is_override, expected, method_id),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn package_explicit_call(
        &mut self,
        b: BuiId,
        ob: ObjId,
        name: Sym,
        nss: &[ObjId],
        ty: Option<ObjId>,
        is_final: bool,
        is_override: bool,
        expected: i32,
        method_id: i32,
        _var_id: i32,
    ) -> i32 {
        let ft = if self.use_static_semantics { Some(self.function_type()) } else { ty };
        // super.ExplicitGet resolves to Builder.ExplicitGet(Namespaces) (Package does not override it).
        let slot_id = self.base_explicit_get(ob, name, nss, ft, true, false, expected, -1);
        let s = self.slot_of(ob, slot_id);
        self.sm(s).set_getter(false);
        let implied = self.add_slot_implicit(ob, slot_id, K_EMPTY, ty);
        let is = self.slot_of(ob, implied);
        self.sm(is).attrs(CALL_THIS_METHOD, method_id);
        self.sm(is).set_final(is_final);
        self.sm(is).set_override(is_override);
        let mn = self.class_method_name(b, name);
        self.sm(is).set_method_name(mn);
        self.sm(is).set_getter(false);
        if method_id >= 0 {
            for &n in nss {
                self.bui_name(b, K_EMPTY, name, n);
            }
        }
        slot_id
    }

    // ---------------------------------------------------------------- Inherit*

    pub fn inherit_call(&mut self, b: BuiId, ob: ObjId, name: Sym, ns: ObjId, explicit: SlotIdx, implicit: SlotIdx) {
        self.add_slot(ob, explicit);
        self.add_slot(ob, implicit);
        let id = self.s(explicit).id;
        self.define_name(ob, K_GET, name, ns, id);
        self.bui_name(b, K_GET, name, ns);
        self.bui_name(b, K_EMPTY, name, ns);
    }

    pub fn inherit_get(&mut self, b: BuiId, ob: ObjId, name: Sym, ns: ObjId, slot: SlotIdx) {
        self.add_slot(ob, slot);
        let id = self.s(slot).id;
        self.define_name(ob, K_GET, name, ns, id);
        self.bui_name(b, K_GET, name, ns);
    }

    pub fn inherit_set(&mut self, b: BuiId, ob: ObjId, name: Sym, ns: ObjId, slot: SlotIdx) {
        self.add_slot(ob, slot);
        let id = self.s(slot).id;
        self.define_name(ob, K_SET, name, ns, id);
        self.bui_name(b, K_SET, name, ns);
    }

    pub fn inherit_var(&mut self, b: BuiId, ob: ObjId, name: Sym, ns: ObjId, slot: SlotIdx) {
        self.add_slot(ob, slot);
        let id = self.s(slot).id;
        self.define_name(ob, K_GET, name, ns, id);
        self.define_name(ob, K_SET, name, ns, id);
        if self.s(slot).var_index() >= 0 {
            self.bui_name(b, K_VAR, name, ns);
        }
    }
}
