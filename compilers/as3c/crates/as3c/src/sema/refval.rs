//! ASC `ReferenceValue`: a name plus the namespaces it may be in, bound to a slot by lookup
//! through the scope chain.

use super::cx::Cx;
use super::intern::Sym;
use super::world::*;
use as3c_syntax::errors::*;

const KIND_MASK: u32 = 0x0000_FF00;
const SCOPE_INDEX_MASK: u32 = 0xFFFF_0000;

#[derive(Clone, Debug)]
pub struct RefVal {
    pub base: Option<ObjId>,
    get_slot_index: i32,
    set_method_slot_index: i32,
    pub ud_bits: Option<BitSet>,
    pub ty: Option<TiId>,
    pub src_position: i32,
    pub slot: Option<SlotIdx>,
    pub name: Sym,
    pub namespaces: NssId,
    pub type_params: Option<Vec<RefId>>,
    pub is_nullable: bool,
    pub has_nullable_anno: bool,
    flags: u32,
    /// The lookup kind, an ASC token value truncated to a signed byte as ASC stores it.
    kind: i8,
}

impl RefVal {
    /// `getKind()`: the stored byte, sign-extended (EMPTY_TOKEN comes back as 123).
    pub fn kind(&self) -> i32 {
        self.kind as i32
    }
    pub fn is_qualified(&self) -> bool {
        self.flags & HAS_QUALIFIER_FLAG != 0
    }
    fn set_qualified(&mut self, q: bool) {
        if q { self.flags |= HAS_QUALIFIER_FLAG } else { self.flags &= !HAS_QUALIFIER_FLAG }
    }
    pub fn is_attribute_identifier(&self) -> bool {
        self.flags & IS_ATTRID_FLAG != 0
    }
    pub fn set_is_attribute_identifier(&mut self, v: bool) {
        if v { self.flags |= IS_ATTRID_FLAG } else { self.flags &= !IS_ATTRID_FLAG }
    }
    pub fn is_type_annotation(&self) -> bool {
        self.flags & TYPE_ANNOTATION_FLAG != 0
    }
    pub fn set_type_annotation(&mut self, v: bool) {
        if v { self.flags |= TYPE_ANNOTATION_FLAG } else { self.flags &= !TYPE_ANNOTATION_FLAG }
    }
    pub fn scope_index(&self) -> i32 {
        ((self.flags & SCOPE_INDEX_MASK) >> 16) as u16 as i16 as i32
    }
    pub fn set_scope_index(&mut self, i: i32) {
        self.flags &= !SCOPE_INDEX_MASK;
        self.flags |= ((i as u32) << 16) & SCOPE_INDEX_MASK;
    }
    pub fn set_kind(&mut self, k: i32) {
        self.kind = k as i8;
        self.flags &= !KIND_MASK;
    }
    pub fn get_slot_index_raw(&self) -> i32 {
        self.get_slot_index
    }
    fn method_slot_index(&self) -> i32 {
        if self.flags & HAS_METHOD_INDEX_FLAG != 0 { self.set_method_slot_index } else { -1 }
    }
    fn set_slot_index(&self) -> i32 {
        if self.flags & HAS_METHOD_INDEX_FLAG != 0 { -1 } else { self.set_method_slot_index }
    }
    fn set_method_slot_index(&mut self, i: i32) {
        self.flags |= HAS_METHOD_INDEX_FLAG;
        self.set_method_slot_index = i;
    }
    fn set_set_slot_index(&mut self, i: i32) {
        self.flags &= !HAS_METHOD_INDEX_FLAG;
        self.set_method_slot_index = i;
    }
    pub fn set_nullable_annotation(&mut self, explicit: bool, nullable: bool) {
        self.has_nullable_anno = explicit;
        self.is_nullable = nullable;
    }
}

impl Cx {
    /// `new ReferenceValue(cx, base, name, qualifier[, kind])`.
    pub fn new_ref(&mut self, base: Option<ObjId>, name: Sym, qualifier: Option<ObjId>, kind: i32) -> RefId {
        let namespaces = self.intern_ns1(qualifier);
        let mut r = RefVal {
            base,
            get_slot_index: -1,
            set_method_slot_index: -1,
            ud_bits: None,
            ty: None,
            src_position: 0,
            slot: None,
            name,
            namespaces,
            type_params: None,
            is_nullable: true,
            has_nullable_anno: false,
            flags: 0,
            kind: kind as i8,
        };
        r.set_qualified(qualifier.is_some());
        r.set_scope_index(-1);
        self.refs.push(r);
        RefId(self.refs.len() as u32 - 1)
    }

    /// `new ReferenceValue(cx, base, name, namespaces[, kind])`. The list is interned (and may
    /// be the very list passed in, as in ASC).
    pub fn new_ref_nss(&mut self, base: Option<ObjId>, name: Sym, namespaces: NssId, kind: i32) -> RefId {
        let namespaces = self.intern_nss(namespaces);
        let mut r = RefVal {
            base,
            get_slot_index: -1,
            set_method_slot_index: -1,
            ud_bits: None,
            ty: None,
            src_position: 0,
            slot: None,
            name,
            namespaces,
            type_params: None,
            is_nullable: true,
            has_nullable_anno: false,
            flags: 0,
            kind: kind as i8,
        };
        r.set_scope_index(-1);
        self.refs.push(r);
        RefId(self.refs.len() as u32 - 1)
    }

    /// `new ReferenceValue(cx, base, name, new Namespaces(...))` from a list given by value.
    pub fn new_ref_vec(&mut self, base: Option<ObjId>, name: Sym, namespaces: Vec<ObjId>, kind: i32) -> RefId {
        let id = self.new_nss(namespaces);
        self.new_ref_nss(base, name, id, kind)
    }

    pub fn ref_namespaces(&self, r: RefId) -> &[ObjId] {
        self.nsl(self.r(r).namespaces)
    }

    pub fn set_ref_qualifier(&mut self, r: RefId, qual: Option<ObjId>) {
        let n = self.intern_ns1(qual);
        let rv = self.rm(r);
        rv.set_qualified(qual.is_some());
        rv.namespaces = n;
    }

    pub fn add_type_param(&mut self, r: RefId, t: RefId) {
        self.rm(r).type_params.get_or_insert_with(Vec::new).push(t);
    }

    pub fn is_config_ref(&self, r: RefId) -> bool {
        let n = self.ref_namespaces(r);
        n.len() == 1 && self.o(n[0]).is_config_ns()
    }

    /// `ReferenceValue.getValue(cx)`.
    pub fn ref_value(&mut self, r: RefId) -> Option<Value> {
        let k = self.r(r).kind();
        let s = self.ref_slot_kind(r, k)?;
        if self.s(s).method_id() < 0 { self.s(s).value() } else { None }
    }

    /// `ReferenceValue.getType(cx)`.
    pub fn ref_type(&mut self, r: RefId) -> TiId {
        let k = self.r(r).kind();
        self.ref_type_kind(r, k)
    }

    pub fn ref_type_kind(&mut self, r: RefId, kind: i32) -> TiId {
        if let Some(t) = self.r(r).ty {
            return t;
        }
        let ud = self.r(r).ud_bits.clone();
        let deftype = self.get_def_type(&ud);
        let mut slottype = None;
        if let Some(s) = self.ref_slot_kind(r, kind) {
            slottype = self.s(s).ty;
        }
        let nt = self.no_type();
        let slottype = match slottype {
            Some(t) => t,
            None => self.default_type_info(nt),
        };
        let stv = self.tv(slottype);
        let dtv = deftype.and_then(|d| self.ti(d).ty);
        let ty =
            if self.type_includes(stv, dtv) { if self.is_numeric_type(stv) || stv == nt { Some(slottype) } else { deftype } } else { Some(slottype) };
        let ty = match ty {
            Some(t) => t,
            None => self.default_type_info(nt),
        };
        self.rm(r).ty = Some(ty);
        ty
    }

    pub fn ref_slot(&mut self, r: RefId) -> Option<SlotIdx> {
        self.ref_slot_kind(r, K_GET)
    }

    /// `ReferenceValue.getSlot(cx, kind)`.
    pub fn ref_slot_kind(&mut self, r: RefId, kind: i32) -> Option<SlotIdx> {
        if self.r(r).slot.is_none() {
            if self.r(r).is_attribute_identifier() {
                return None;
            }
            self.rm(r).set_kind(if kind == K_SET { K_SET } else { K_GET });
            if self.ref_lookup(r) {
                if kind == self.r(r).kind() {
                    return self.r(r).slot;
                }
            } else if kind != K_GET {
                return None;
            }
        }
        let mut slot = self.r(r).slot;
        if self.r(r).kind() != kind {
            let base = if let Some(b) = self.r(r).base {
                b
            } else {
                let si = self.r(r).scope_index();
                if si >= 0 && (si as usize) < self.scopes.len() {
                    self.scopes[si as usize]
                } else {
                    return None;
                }
            };
            match kind {
                K_SET => {
                    let i = self.r(r).set_slot_index();
                    slot = self.get_slot(base, i);
                    let rv = self.rm(r);
                    rv.slot = slot;
                    rv.set_kind(K_SET);
                }
                K_GET => {
                    let i = self.r(r).get_slot_index;
                    slot = self.get_slot(base, i);
                    let rv = self.rm(r);
                    rv.slot = slot;
                    rv.set_kind(K_GET);
                }
                _ => {
                    let i = self.r(r).get_slot_index;
                    slot = self.get_slot(base, i);
                    let rv = self.rm(r);
                    rv.slot = slot;
                    rv.set_kind(K_GET);
                    if let Some(s) = slot {
                        let index = self.s(s).implies(kind);
                        slot = self.get_slot(base, index);
                    }
                }
            }
            if let Some(s) = slot
                && self.check_version
                && self.s(s).version as i32 > self.version()
            {
                let (pos, name) = (self.r(r).src_position, self.str(self.r(r).name));
                let (sv, v) = (self.s(s).version.to_string(), self.version().to_string());
                self.error(pos, kError_WrongVersion, &[&name, &sv, &v]);
            }
        }
        slot
    }

    /// `ReferenceValue.lookup(cx, flags)`.
    pub fn ref_lookup(&mut self, r: RefId) -> bool {
        let mut found = false;
        if self.r(r).base.is_none() {
            let lowest = if self.r(r).is_type_annotation() { 0 } else { self.with_depth + 1 };
            let mut i = self.scopes.len() as i32 - 1;
            while i >= lowest {
                let scope = self.scopes[i as usize];
                self.rm(r).base = Some(scope);
                found = self.ref_lookup_with_base(r);
                if found {
                    self.rm(r).set_scope_index(i);
                    break;
                }
                i -= 1;
            }
            self.rm(r).base = None;
        } else {
            found = self.ref_lookup_with_base(r);
        }
        found
    }

    pub fn ref_lookup_with_base(&mut self, r: RefId) -> bool {
        if !self.r(r).is_qualified() { self.ref_find_unqualified(r) } else { self.ref_find_qualified(r) }
    }

    fn ref_find_qualified(&mut self, r: RefId) -> bool {
        let nss = self.ref_namespaces(r).to_vec();
        let (name, kind) = (self.r(r).name, self.r(r).kind());
        for qualifier in nss {
            let mut obj = self.r(r).base;
            while let Some(o) = obj {
                if self.has_name(o, kind, name, qualifier) {
                    if self.r(r).type_params.is_some() {
                        let index = self.get_slot_index(o, kind, name, Some(qualifier));
                        let slot = self.get_slot(o, index);
                        self.bind_to_type_param_slot(r, o, qualifier, slot);
                    } else {
                        self.bind_to_slot(r, name, o, qualifier);
                    }
                    return true;
                }
                obj = self.proto(o);
            }
        }
        false
    }

    fn ref_find_unqualified(&mut self, r: RefId) -> bool {
        let (name, kind) = (self.r(r).name, self.r(r).kind());
        let mut obj = self.r(r).base;
        while let Some(o) = obj {
            let mut nss = self.ref_namespaces(r).to_vec();
            if let Some(mut has) = self.has_names(o, kind, name, &mut nss, true) {
                let mut local_qualifier = None;
                let mut error_reported = false;
                if kind == K_SET || kind == K_GET {
                    let opposite = if kind == K_SET { K_GET } else { K_SET };
                    let mut nss2 = self.ref_namespaces(r).to_vec();
                    if let Some(has2) = self.has_names(o, opposite, name, &mut nss2, true) {
                        let only_protected = has.len() == 1 && self.o(has[0]).is_protected();
                        for &q in &has2 {
                            local_qualifier = Some(q);
                            if !error_reported && !(only_protected && self.o(q).is_protected()) && !has.contains(&q) {
                                has.push(q);
                                break;
                            }
                        }
                    }
                }
                let mut last_index = 0;
                let mut slot = None;
                for &q in &has.clone() {
                    local_qualifier = Some(q);
                    let index = self.get_slot_index(o, kind, name, Some(q));
                    slot = self.get_slot(o, index);
                    if let Some(s) = slot
                        && self.s(s).base_node.is_none()
                    {
                        if last_index != 0 && index != last_index && !error_reported {
                            let pos = self.r(r).src_position;
                            let n = self.str(name);
                            self.error(pos, kError_AmbiguousReference, &[&n]);
                            error_reported = true;
                        }
                        last_index = index;
                    }
                }
                let q = local_qualifier.expect("hasNames returned an empty list");
                if self.r(r).type_params.is_some() {
                    self.bind_to_type_param_slot(r, o, q, slot);
                } else {
                    self.bind_to_slot(r, name, o, q);
                }
                return true;
            }
            obj = self.proto(o);
        }
        false
    }

    fn bind_to_type_param_slot(&mut self, r: RefId, obj: ObjId, qualifier: ObjId, s: Option<SlotIdx>) {
        let Some(s) = s else { return };
        let Some(Value::Obj(factory)) = self.s(s).value() else {
            return;
        };
        if !self.is_type(factory) {
            return;
        }
        let params = self.r(r).type_params.clone().unwrap_or_default();
        let mut types: Vec<ObjId> = Vec::new();
        for (i, &p) in params.iter().enumerate() {
            let ts = self.ref_slot(p);
            if let Some(ts) = ts {
                if let Some(Value::Obj(v)) = self.s(ts).value()
                    && self.is_type(v)
                {
                    types.push(v);
                }
            } else {
                let pns = self.public_namespace();
                if self.str(self.r(p).name) == "*" && self.ref_namespaces(p).contains(&pns) {
                    types.push(self.no_type());
                }
            }
            if types.len() != i + 1 {
                self.rm(r).slot = None;
                return;
            }
        }
        if self.td(factory).is_parameterized {
            let type_names: Vec<QName> = types.iter().map(|&t| self.td(t).qname.clone().expect("type name")).collect();
            let fullname = QName { ns: Some(qualifier), name: self.r(r).name, params: Some(type_names) };
            let name = self.qname_name_part(&fullname);
            if !self.has_name(obj, K_GET, name, qualifier) {
                let tt = self.type_type();
                let slot_id = self.implicit_var_1(obj, name, qualifier, Some(tt), -1, -1, -1);
                let mut cframe = self.td(types[0]).parameterized_types.get(&name).copied();
                if cframe.is_none() {
                    let c = self.instantiate_parameterized_type(&fullname);
                    self.tdm(types[0]).parameterized_types.insert(name, c);
                    cframe = Some(c);
                }
                let cframe = cframe.unwrap();
                let slot = self.get_slot(obj, slot_id).unwrap();
                self.sm(slot).set_value(Some(Value::Obj(cframe)));
                self.sm(slot).set_const(true);
                self.sm(slot).declared_by = None;
                self.implicit_call(obj, slot_id, Some(cframe), CALL_METHOD, -1, -1);
                self.implicit_construct(obj, slot_id, Some(cframe), CALL_METHOD, -1, -1);
                if factory == self.vector_type() {
                    self.tdm(cframe).indexed_type = Some(types[0]);
                }
            }
            self.bind_to_slot(r, name, obj, qualifier);
        } else {
            self.internal_error("type parameters with a non-parameterized type");
        }
    }

    fn bind_to_slot(&mut self, r: RefId, name: Sym, obj: ObjId, qualifier: ObjId) {
        let set_index = self.get_slot_index(obj, K_SET, name, Some(qualifier));
        let get_index = self.get_slot_index(obj, K_GET, name, Some(qualifier));
        let method_index = self.get_slot_index(obj, K_EMPTY, name, Some(qualifier));
        self.rm(r).get_slot_index = get_index;
        if method_index != -1 {
            self.rm(r).set_method_slot_index(method_index);
        } else {
            self.rm(r).set_set_slot_index(set_index);
        }
        let kind = self.r(r).kind();
        let i = self.get_slot_index(obj, kind, name, Some(qualifier));
        let slot = self.get_slot(obj, i);
        self.rm(r).slot = slot;
        if self.check_version
            && let Some(s) = slot
            && self.s(s).version as i32 > self.version()
        {
            let (pos, n) = (self.r(r).src_position, self.str(self.r(r).name));
            let (sv, v) = (self.s(s).version.to_string(), self.version().to_string());
            self.error(pos, kError_WrongVersion, &[&n, &sv, &v]);
        }
        let xml = self.xml_type();
        let xml_list = self.xml_list_type();
        let is_xml_property = match slot.and_then(|s| self.s(s).declared_by) {
            Some(d) => match self.o(d).ty {
                Some(t) => self.ti(t).ty == Some(xml) || self.ti(t).ty == Some(xml_list),
                None => false,
            },
            None => false,
        };
        if self.use_static_semantics && !is_xml_property && self.r(r).type_params.is_none() {
            self.set_ref_qualifier(r, Some(qualifier));
        }
    }

    /// `ReferenceValue.calcUseDefinitions`.
    pub fn ref_calc_use_definitions(&mut self, r: RefId, rch_bits: &Option<BitSet>) {
        self.ref_slot_kind(r, K_GET);
        let gi = self.r(r).get_slot_index;
        if gi < 0 {
            return;
        }
        let nt = self.no_type();
        let base = self.r(r).base;
        let slot = if let Some(b) = base
            && {
                let bt = self.obj_type(b);
                self.ti(bt).ty == Some(nt)
            } {
            self.get_slot(b, gi)
        } else if self.r(r).scope_index() == 0 {
            self.global.and_then(|g| self.get_slot(g, gi))
        } else if self.r(r).scope_index() == self.scopes.len() as i32 - 1 {
            let s = self.scope();
            self.get_slot(s, gi)
        } else {
            return;
        };
        if let Some(s) = slot {
            let db = self.s(s).def_bits.clone();
            self.rm(r).ud_bits = BitSet::and(rch_bits, &db);
        }
    }

    pub fn ref_used_before_initialized(&self, r: RefId) -> bool {
        BitSet::is_empty(&self.r(r).ud_bits)
    }

    pub fn ref_slot_index(&self, r: RefId, kind: i32) -> i32 {
        match kind {
            K_GET => self.r(r).get_slot_index,
            K_SET => self.r(r).set_slot_index(),
            K_EMPTY => self.r(r).method_slot_index(),
            _ => -1,
        }
    }

    /// `getDiagnosticTypeName`.
    pub fn ref_diagnostic_type_name(&self, r: RefId) -> Sym {
        match &self.r(r).type_params {
            Some(p) if !p.is_empty() => self.ref_diagnostic_type_name(p[0]),
            _ => self.r(r).name,
        }
    }

    /// `toMultiName()`.
    pub fn ref_to_multiname(&self, r: RefId) -> String {
        let nss: Vec<String> = self.ref_namespaces(r).iter().map(|&n| self.str(self.o(n).name)).collect();
        format!("[{}]::{}", nss.join(", "), self.str(self.r(r).name))
    }
}
