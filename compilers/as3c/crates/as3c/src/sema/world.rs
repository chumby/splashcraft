//! ASC's compile-time object model (`macromedia.asc.semantics`: `Value`, `ObjectValue`,
//! `TypeValue`, `NamespaceValue`, `TypeInfo`, `Slot`, `QName`, and `util.Names`), as arenas.
//!
//! Java object references become ids. Objects that ASC shares (a slot inherited into a derived
//! class, an interned namespace list) are shared ids here too, so mutations show through the
//! same way.

use std::collections::HashMap;

use super::intern::Sym;
use as3c_syntax::NodeId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SlotIdx(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TiId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RefId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BuiId(pub u32);
/// A `Namespaces` list that may be shared (interned, or a FlowAnalyzer set that references
/// alias).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NssId(pub u32);

/// ASC `Value`: an `ObjectValue` (or subclass) or a `ReferenceValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Obj(ObjId),
    Ref(RefId),
}

impl Value {
    pub fn obj(self) -> Option<ObjId> {
        match self {
            Value::Obj(o) => Some(o),
            Value::Ref(_) => None,
        }
    }
    pub fn as_ref(self) -> Option<RefId> {
        match self {
            Value::Ref(r) => Some(r),
            Value::Obj(_) => None,
        }
    }
}

// Value flags (ASC Value.java).
pub const HAS_VALUE_FLAG: u32 = 1;
pub const HAS_METHOD_INDEX_FLAG: u32 = 2;
pub const HAS_QUALIFIER_FLAG: u32 = 4;
pub const IS_PACKAGE_FLAG: u32 = 8;
pub const IS_ATTRID_FLAG: u32 = 16;
pub const TYPE_ANNOTATION_FLAG: u32 = 32;

// Namespace kinds (ASC Context.NS_*).
pub const NS_PUBLIC: u8 = 0;
pub const NS_INTERNAL: u8 = 1;
pub const NS_PRIVATE: u8 = 2;
pub const NS_PROTECTED: u8 = 3;
pub const NS_EXPLICIT: u8 = 4;
pub const NS_STATIC_PROTECTED: u8 = 5;

// Type ids (ASC RuntimeConstants.TYPE_*): bit flags, ANDed to test compatibility.
pub const TYPE_BOOLEAN: i32 = 1 << 0;
pub const TYPE_NUMBER: i32 = 1 << 1;
pub const TYPE_STRING: i32 = 1 << 2;
pub const TYPE_NULL: i32 = 1 << 4;
pub const TYPE_BOOL: i32 = 1 << 5;
pub const TYPE_DOUBLE: i32 = 1 << 6;
pub const TYPE_TYPE: i32 = 1 << 7;
pub const TYPE_INT: i32 = 1 << 8;
pub const TYPE_UINT: i32 = 1 << 9;
pub const TYPE_UINT_EXTERNAL: i32 = 1 << 9;
pub const TYPE_VOID: i32 = 1 << 10;
pub const TYPE_FUNCTION: i32 = 1 << 11;
pub const TYPE_ARRAY: i32 = 1 << 12;
pub const TYPE_OBJECT: i32 = 1 << 13;
pub const TYPE_XML: i32 = 1 << 14;
pub const TYPE_NONE: i32 = 1 << 15;
pub const TYPE_DECIMAL: i32 = 1 << 16;

/// ASC `QName` / `ParameterizedName`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QName {
    pub ns: Option<ObjId>,
    pub name: Sym,
    /// `Some` for a `ParameterizedName` (`Vector.<T>`).
    pub params: Option<Vec<QName>>,
}

impl QName {
    pub fn new(ns: ObjId, name: Sym) -> QName {
        QName { ns: Some(ns), name, params: None }
    }
}

/// What kind of `ObjectValue` subclass an object is.
#[derive(Clone, Debug)]
pub enum ObjKind {
    Plain,
    Type(Box<TypeData>),
    Namespace(NsData),
    /// `ObjectValueWrapper`: name lookups go to the wrapped object.
    Wrapper(ObjId),
}

#[derive(Clone, Debug, Default)]
pub struct NsData {
    pub ns_kind: u8,
    pub config_ns: bool,
    /// `UnresolvedNamespace` (FlowAnalyzer's forward namespace references).
    pub unresolved: Option<Box<UnresolvedNs>>,
}

#[derive(Clone, Debug)]
pub struct UnresolvedNs {
    pub node: Option<NodeId>,
    pub r: Option<RefId>,
    pub resolved: bool,
    /// The context errors are reported against (ASC copies the Context).
    pub ctx: usize,
}

#[derive(Clone, Debug)]
pub struct TypeData {
    pub prototype: Option<ObjId>,
    pub baseclass: Option<ObjId>,
    pub is_parameterized: bool,
    pub indexed_type: Option<ObjId>,
    pub qname: Option<QName>,
    pub type_id: i32,
    pub resolved: bool,
    pub default_typeinfo: Option<TiId>,
    pub explicit_nullable_typeinfo: Option<TiId>,
    pub explicit_nonnullable_typeinfo: Option<TiId>,
    pub is_nullable: bool,
    pub parameterized_types: HashMap<Sym, ObjId>,
}

impl TypeData {
    pub fn new(qname: Option<QName>, type_id: i32) -> TypeData {
        TypeData {
            prototype: None,
            baseclass: None,
            is_parameterized: false,
            indexed_type: None,
            qname,
            type_id,
            resolved: false,
            default_typeinfo: None,
            explicit_nullable_typeinfo: None,
            explicit_nonnullable_typeinfo: None,
            is_nullable: true,
            parameterized_types: HashMap::new(),
        }
    }
}

/// ASC `ObjectValue`.
#[derive(Clone, Debug)]
pub struct Obj {
    pub kind: ObjKind,
    pub builder: Option<BuiId>,
    pub ty: Option<TiId>,
    pub value: Sym,
    pub flags: u32,
    pub names: Option<Names>,
    /// Sorted by slot id (ASC `Slots`).
    pub slots: Vec<SlotIdx>,
    pub proto: Option<ObjId>,
    pub name: Sym,
    pub base_objs: Vec<ObjId>,
    pub protected_ns: Option<ObjId>,
    pub base_protected_ns: Option<ObjId>,
    pub method_info: i32,
    pub var_count: i32,
    pub activation: Option<ObjId>,
    pub init_only_view: bool,
    /// ASC `getDeferredClassMap()`: TypeValue → ClassDefinitionNode.
    pub deferred_class_map: Vec<(ObjId, NodeId)>,
    pub number_usage: Option<NumberUsage>,
    /// ASC `slot_ids`: the slot ids an earlier definition of this object used, handed out again
    /// (set by `clearInstance(..., save_slot_ids = true)`, never reset).
    pub slot_ids: Option<SlotIdCache>,
}

/// ASC `ObjectValue.SlotIDCache`: ranges of contiguous slot ids (lo, hi pairs) to reuse.
#[derive(Clone, Debug)]
pub struct SlotIdCache {
    boundaries: Vec<i32>,
    cur_range_index: usize,
    cur_slot_id: i32,
}

impl SlotIdCache {
    /// `SlotIDCache(slots)`: `ids` are the slot ids in `Slots` order (ascending), not empty.
    pub fn new(ids: &[i32]) -> SlotIdCache {
        let (lo, hi) = (ids[0], ids[ids.len() - 1]);
        let mut boundaries = Vec::new();
        if ids.len() as i64 - 1 == hi as i64 - lo as i64 {
            boundaries.extend([lo, hi]);
        } else {
            let (mut start, mut last) = (lo, lo);
            for &id in &ids[1..] {
                if id != last + 1 {
                    boundaries.extend([start, last]);
                    start = id;
                }
                last = id;
            }
            boundaries.extend([start, last]);
        }
        SlotIdCache { cur_slot_id: boundaries[0], boundaries, cur_range_index: 0 }
    }

    /// `getNextSlotID`: the next cached id, or `None` when the caller takes a fresh one.
    pub fn next_slot_id(&mut self) -> Option<i32> {
        if self.cur_slot_id > *self.boundaries.last().unwrap() {
            return None;
        }
        while self.cur_range_index + 1 < self.boundaries.len() {
            let hi = self.boundaries[self.cur_range_index + 1];
            if self.cur_slot_id > hi {
                self.cur_range_index += 2;
                if self.cur_range_index + 1 < self.boundaries.len() {
                    self.cur_slot_id = self.boundaries[self.cur_range_index];
                }
            } else {
                let id = self.cur_slot_id;
                self.cur_slot_id += 1;
                return Some(id);
            }
        }
        None
    }
}

impl Obj {
    pub fn plain() -> Obj {
        Obj {
            kind: ObjKind::Plain,
            builder: None,
            ty: None,
            value: Sym::EMPTY,
            flags: 0,
            names: None,
            slots: Vec::new(),
            proto: None,
            name: Sym::EMPTY,
            base_objs: Vec::new(),
            protected_ns: None,
            base_protected_ns: None,
            method_info: -1,
            var_count: 0,
            activation: None,
            init_only_view: false,
            deferred_class_map: Vec::new(),
            number_usage: None,
            slot_ids: None,
        }
    }

    pub fn has_value(&self) -> bool {
        self.flags & HAS_VALUE_FLAG != 0
    }

    pub fn is_package(&self) -> bool {
        self.flags & IS_PACKAGE_FLAG != 0
    }

    pub fn set_package(&mut self, p: bool) {
        if p { self.flags |= IS_PACKAGE_FLAG } else { self.flags &= !IS_PACKAGE_FLAG }
    }

    pub fn set_value(&mut self, v: Sym) {
        self.flags |= HAS_VALUE_FLAG;
        self.value = v;
    }

    pub fn ns_kind(&self) -> u8 {
        match &self.kind {
            ObjKind::Namespace(n) => n.ns_kind,
            _ => NS_PUBLIC,
        }
    }

    pub fn is_internal(&self) -> bool {
        matches!(&self.kind, ObjKind::Namespace(n) if n.ns_kind == NS_INTERNAL)
    }
    pub fn is_protected(&self) -> bool {
        matches!(&self.kind, ObjKind::Namespace(n) if n.ns_kind == NS_PROTECTED)
    }
    pub fn is_private(&self) -> bool {
        matches!(&self.kind, ObjKind::Namespace(n) if n.ns_kind == NS_PRIVATE)
    }
    pub fn is_config_ns(&self) -> bool {
        matches!(&self.kind, ObjKind::Namespace(n) if n.config_ns)
    }
    pub fn is_namespace_value(&self) -> bool {
        matches!(&self.kind, ObjKind::Namespace(_))
    }

    pub fn td(&self) -> Option<&TypeData> {
        match &self.kind {
            ObjKind::Type(t) => Some(t),
            _ => None,
        }
    }

    pub fn td_mut(&mut self) -> Option<&mut TypeData> {
        match &mut self.kind {
            ObjKind::Type(t) => Some(t),
            _ => None,
        }
    }

    pub fn is_type(&self) -> bool {
        matches!(&self.kind, ObjKind::Type(_))
    }
}

/// ASC `NumberUsage` (the `use precision/rounding/...` pragma state).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct NumberUsage {
    pub usage: i32,
    pub rounding: i32,
    pub precision: i32,
    pub floating_usage: i32,
}

/// ASC `TypeInfo`.
#[derive(Clone, Debug)]
pub struct TypeInfo {
    pub is_nullable: bool,
    pub is_default: bool,
    pub ty: Option<ObjId>,
    pub prototype: Option<ObjId>,
    pub name: Option<QName>,
}

// Slot call sequences and flags (ASC Slot.java).
pub const PUSH_NONE: i32 = 0;
pub const PUSH_ENV: i32 = 1;
pub const PUSH_THIS: i32 = 2;
pub const PUSH_OPD1: i32 = 4;
pub const PUSH_OPD2: i32 = 8;
pub const PUSH_ARGS: i32 = 16;
pub const PUSH_SIZE: i32 = 32;
pub const CALL_EMPTY: i32 = PUSH_NONE;
pub const CALL_UNARY: i32 = PUSH_OPD1 | PUSH_ARGS;
pub const CALL_THIS_UNARY: i32 = PUSH_THIS | PUSH_OPD1 | PUSH_ARGS;
pub const CALL_BINARY: i32 = PUSH_OPD1 | PUSH_OPD2;
pub const CALL_METHOD: i32 = PUSH_ARGS;
pub const CALL_THIS_METHOD: i32 = PUSH_THIS | PUSH_ARGS;
pub const DISPATCH_FINAL: i32 = 0;
pub const DISPATCH_VIRTUAL: i32 = 1;
pub const PARAM_REQUIRED: u8 = 0;
pub const PARAM_OPTIONAL: u8 = 1;
pub const PARAM_REST: u8 = 2;
pub const PARAM_VOID: u8 = 3;

const FINAL_FLAG: u32 = 1;
const OVERRIDE_FLAG: u32 = 2;
const CONST_FLAG: u32 = 4;
const IMPORTED_FLAG: u32 = 8;
const INTRINSIC_FLAG: u32 = 16;
const NEEDS_INIT_FLAG: u32 = 32;
const METHOD_FLAG: u32 = 64;
const CALL_SEQUENCE_MASK: u32 = 0x0000_FF00;
const DISPATCH_KIND_MASK: u32 = 0x00FF_0000;

/// One metadata tag on a slot or definition (ASC `MetaData`).
#[derive(Clone, Debug, PartialEq)]
pub struct MetaData {
    pub id: Sym,
    /// (key, value); key `None` for a keyless value.
    pub values: Vec<(Option<Sym>, Sym)>,
}

#[derive(Clone, Debug)]
pub enum SlotKind {
    Variable { var_index: i32, typeref: Option<RefId>, method_name: Option<Sym> },
    Method { method_name: Sym, method_id: i32, decl_styles: Option<Vec<u8>> },
}

/// lhs type → (rhs type → slot id), in insertion order.
pub type BinaryOverloads = Vec<(ObjId, Vec<(ObjId, i32)>)>;

/// ASC `Slot` (`VariableSlot` or `MethodSlot`).
#[derive(Clone, Debug)]
pub struct Slot {
    pub id: i32,
    pub declared_by: Option<ObjId>,
    flags: u32,
    pub def_bits: Option<BitSet>,
    value: Option<Value>,
    pub ty: Option<TiId>,
    pub types: Option<Vec<TiId>>,
    pub version: u8,
    pub kind: SlotKind,
    // ASC keeps these in an aux array.
    pub overridden_slot: Option<SlotIdx>,
    pub embedded_data: Option<NodeId>,
    pub metadata: Option<Vec<MetaData>>,
    pub base_node: Option<NodeId>,
    pub impl_node: Option<NodeId>,
    pub unary_overloads: Option<Vec<(ObjId, i32)>>,
    pub binary_overloads: Option<BinaryOverloads>,
    pub debug_name: Option<Sym>,
    pub implicit_call: Option<i32>,
    pub implicit_construct: Option<i32>,
}

impl Slot {
    pub fn new(ty: Option<TiId>, id: i32, kind: SlotKind) -> Slot {
        let mut s = Slot {
            id,
            declared_by: None,
            flags: OVERRIDE_FLAG,
            def_bits: None,
            value: None,
            ty,
            types: None,
            version: 0,
            kind,
            overridden_slot: None,
            embedded_data: None,
            metadata: None,
            base_node: None,
            impl_node: None,
            unary_overloads: None,
            binary_overloads: None,
            debug_name: None,
            implicit_call: None,
            implicit_construct: None,
        };
        s.set_call_sequence(CALL_THIS_UNARY);
        s.set_dispatch_kind(DISPATCH_FINAL);
        s
    }

    fn flag(&self, f: u32) -> bool {
        self.flags & f != 0
    }
    fn set_flag(&mut self, f: u32, v: bool) {
        if v { self.flags |= f } else { self.flags &= !f }
    }
    pub fn is_final(&self) -> bool {
        self.flag(FINAL_FLAG)
    }
    pub fn set_final(&mut self, v: bool) {
        self.set_flag(FINAL_FLAG, v)
    }
    pub fn is_override(&self) -> bool {
        self.flag(OVERRIDE_FLAG)
    }
    pub fn set_override(&mut self, v: bool) {
        self.set_flag(OVERRIDE_FLAG, v)
    }
    pub fn is_const(&self) -> bool {
        self.flag(CONST_FLAG)
    }
    pub fn set_const(&mut self, v: bool) {
        self.set_flag(CONST_FLAG, v)
    }
    pub fn is_imported(&self) -> bool {
        self.flag(IMPORTED_FLAG)
    }
    pub fn set_imported(&mut self, v: bool) {
        self.set_flag(IMPORTED_FLAG, v)
    }
    pub fn is_intrinsic(&self) -> bool {
        self.flag(INTRINSIC_FLAG)
    }
    pub fn set_intrinsic(&mut self, v: bool) {
        self.set_flag(INTRINSIC_FLAG, v)
    }
    pub fn needs_init(&self) -> bool {
        self.flag(NEEDS_INIT_FLAG)
    }
    pub fn set_needs_init(&mut self, v: bool) {
        self.set_flag(NEEDS_INIT_FLAG, v)
    }
    pub fn is_getter(&self) -> bool {
        !self.flag(METHOD_FLAG)
    }
    pub fn set_getter(&mut self, v: bool) {
        self.set_flag(METHOD_FLAG, !v)
    }
    pub fn call_sequence(&self) -> i32 {
        ((self.flags & CALL_SEQUENCE_MASK) >> 8) as i32
    }
    pub fn set_call_sequence(&mut self, c: i32) {
        self.flags &= !CALL_SEQUENCE_MASK;
        self.flags |= ((c as u32) << 8) & CALL_SEQUENCE_MASK;
    }
    pub fn dispatch_kind(&self) -> i32 {
        ((self.flags & DISPATCH_KIND_MASK) >> 16) as i32
    }
    pub fn set_dispatch_kind(&mut self, d: i32) {
        self.flags &= !DISPATCH_KIND_MASK;
        self.flags |= ((d as u32) << 16) & DISPATCH_KIND_MASK;
    }

    pub fn is_variable(&self) -> bool {
        matches!(self.kind, SlotKind::Variable { .. })
    }

    /// `VariableSlot.getValue` returns the value only for consts.
    pub fn value(&self) -> Option<Value> {
        match self.kind {
            SlotKind::Variable { .. } => {
                if self.is_const() {
                    self.value
                } else {
                    None
                }
            }
            SlotKind::Method { .. } => self.value,
        }
    }

    /// `getInitializerValue` (and `Slot.getValue` for methods).
    pub fn raw_value(&self) -> Option<Value> {
        self.value
    }

    pub fn set_value(&mut self, v: Option<Value>) {
        self.value = v;
    }

    pub fn obj_value(&self) -> Option<ObjId> {
        self.value().and_then(Value::obj)
    }

    pub fn var_index(&self) -> i32 {
        match self.kind {
            SlotKind::Variable { var_index, .. } => var_index,
            SlotKind::Method { .. } => -1,
        }
    }

    /// `setVarIndex`. ASC throws for a method slot; callers only do this for variables.
    pub fn set_var_index(&mut self, v: i32) {
        if let SlotKind::Variable { var_index, .. } = &mut self.kind {
            *var_index = v;
        }
    }

    pub fn method_id(&self) -> i32 {
        match self.kind {
            SlotKind::Variable { .. } => -1,
            SlotKind::Method { method_id, .. } => method_id,
        }
    }

    pub fn set_method_id(&mut self, id: i32) {
        if let SlotKind::Method { method_id, .. } = &mut self.kind {
            *method_id = id;
        }
    }

    pub fn method_name(&self) -> Sym {
        match &self.kind {
            SlotKind::Variable { method_name, .. } => method_name.unwrap_or(Sym::EMPTY),
            SlotKind::Method { method_name, .. } => *method_name,
        }
    }

    pub fn set_method_name(&mut self, n: Sym) {
        match &mut self.kind {
            SlotKind::Variable { method_name, .. } => *method_name = Some(n),
            SlotKind::Method { method_name, .. } => *method_name = n,
        }
    }

    pub fn typeref(&self) -> Option<RefId> {
        match self.kind {
            SlotKind::Variable { typeref, .. } => typeref,
            SlotKind::Method { .. } => None,
        }
    }

    pub fn set_typeref(&mut self, r: Option<RefId>) {
        if let SlotKind::Variable { typeref, .. } = &mut self.kind {
            *typeref = r;
        }
    }

    /// `setType`; for a variable slot it also clears the type reference.
    pub fn set_type(&mut self, t: Option<TiId>) {
        if let SlotKind::Variable { typeref, .. } = &mut self.kind {
            *typeref = None;
        }
        self.ty = t;
    }

    pub fn decl_styles(&self) -> Option<&Vec<u8>> {
        match &self.kind {
            SlotKind::Method { decl_styles, .. } => decl_styles.as_ref(),
            SlotKind::Variable { .. } => None,
        }
    }

    pub fn set_decl_styles(&mut self, d: Option<Vec<u8>>) {
        if let SlotKind::Method { decl_styles, .. } = &mut self.kind {
            *decl_styles = d;
        }
    }

    pub fn add_decl_style(&mut self, style: u8) {
        if let SlotKind::Method { decl_styles, .. } = &mut self.kind {
            decl_styles.get_or_insert_with(Vec::new).push(style);
        }
    }

    pub fn add_type(&mut self, t: TiId) {
        self.types.get_or_insert_with(Vec::new).push(t);
    }

    pub fn attrs(&mut self, call_seq: i32, method_id: i32) {
        self.set_call_sequence(call_seq);
        // VariableSlot.setMethodID throws unless -1; ASC only passes -1 for variables.
        self.set_method_id(method_id);
    }

    pub fn implicit(&mut self, kind: i32, slot_index: i32) {
        match kind {
            K_EMPTY => self.implicit_call = Some(slot_index),
            K_NEW => self.implicit_construct = Some(slot_index),
            _ => {}
        }
    }

    pub fn implies(&self, kind: i32) -> i32 {
        match kind {
            K_EMPTY => self.implicit_call.unwrap_or(0),
            K_NEW => self.implicit_construct.unwrap_or(0),
            _ => 0,
        }
    }

    /// `addDefBits(mask)`.
    pub fn add_def_bits(&mut self, mask: &Option<BitSet>) {
        self.def_bits = BitSet::set(self.def_bits.take(), mask);
    }

    pub fn add_metadata(&mut self, m: MetaData) {
        self.metadata.get_or_insert_with(Vec::new).push(m);
    }
}

/// ASC `util.BitSet`: words of 64 bits; ASC passes `null` for an empty set, which is
/// `Option<BitSet>` here. The static helpers are free functions on options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BitSet(pub Vec<u64>);

impl BitSet {
    fn with_bits(nbits: usize) -> BitSet {
        BitSet(vec![0; nbits.div_ceil(64)])
    }

    fn size(s: &Option<BitSet>) -> usize {
        s.as_ref().map(|b| b.0.len() * 64).unwrap_or(0)
    }

    pub fn is_empty(b: &Option<BitSet>) -> bool {
        match b {
            None => true,
            Some(b) => b.0.iter().all(|&w| w == 0),
        }
    }

    pub fn get(b: &Option<BitSet>, index: usize) -> bool {
        match b {
            Some(b) => b.0.get(index >> 6).map(|w| w & (1u64 << (index & 63)) != 0).unwrap_or(false),
            None => false,
        }
    }

    /// `BitSet.and(a, b)`: null if either is empty.
    pub fn and(a: &Option<BitSet>, b: &Option<BitSet>) -> Option<BitSet> {
        if BitSet::is_empty(a) || BitSet::is_empty(b) {
            return None;
        }
        let minsize = BitSet::size(a).min(BitSet::size(b));
        let mut t = BitSet::with_bits(minsize);
        let (a, b) = (a.as_ref().unwrap(), b.as_ref().unwrap());
        for i in 0..minsize >> 6 {
            t.0[i] = a.0[i] & b.0[i];
        }
        Some(t)
    }

    fn set_in_place(&mut self, s: &Option<BitSet>) {
        let ss = BitSet::size(s);
        if ss > self.0.len() * 64 {
            self.0.resize(ss >> 6, 0);
        }
        if let Some(s) = s {
            for i in (0..s.0.len()).rev() {
                self.0[i] |= s.0[i];
            }
        }
    }

    fn reset_in_place(&mut self, r: &Option<BitSet>) {
        let minlen = (self.0.len() * 64).min(BitSet::size(r)) >> 6;
        if let Some(r) = r {
            for i in 0..minlen {
                self.0[i] &= !r.0[i];
            }
        }
    }

    /// `BitSet.set(target, s)`: target |= s (target created if null and s non-empty-sized).
    pub fn set(target: Option<BitSet>, s: &Option<BitSet>) -> Option<BitSet> {
        if BitSet::size(s) > 0 {
            let mut t = target.unwrap_or_else(|| BitSet::with_bits(BitSet::size(s)));
            t.set_in_place(s);
            Some(t)
        } else {
            target
        }
    }

    /// `BitSet.reset_set(target, r, s)`: target = (target & ~r) | s.
    pub fn reset_set(target: Option<BitSet>, r: &Option<BitSet>, s: &Option<BitSet>) -> Option<BitSet> {
        let mut target = target;
        if let Some(t) = &mut target {
            t.reset_in_place(r);
        }
        if s.is_some() {
            let mut t = target.unwrap_or_else(|| BitSet::with_bits(BitSet::size(s)));
            t.set_in_place(s);
            target = Some(t);
        }
        target
    }

    /// `BitSet.xor(a, b)`; returns `b` (or `a`) itself when the other is empty.
    pub fn xor(a: &Option<BitSet>, b: &Option<BitSet>) -> Option<BitSet> {
        if BitSet::is_empty(a) {
            return b.clone();
        }
        if BitSet::is_empty(b) {
            return a.clone();
        }
        let (sa, sb) = (BitSet::size(a), BitSet::size(b));
        let minlen = sa.min(sb) >> 6;
        let maxlen = sa.max(sb) >> 6;
        let mut t = BitSet(vec![0; maxlen]);
        let (a, b) = (a.as_ref().unwrap(), b.as_ref().unwrap());
        for i in 0..minlen {
            t.0[i] = a.0[i] ^ b.0[i];
        }
        if a.0.len() > minlen {
            for i in (minlen..a.0.len()).rev() {
                t.0[i] = a.0[i];
            }
        } else if b.0.len() > minlen {
            for i in (minlen..b.0.len()).rev() {
                t.0[i] = b.0[i];
            }
        }
        Some(t)
    }

    /// `BitSet.set(target, index, value)`.
    pub fn set_bit(target: Option<BitSet>, index: usize, value: bool) -> Option<BitSet> {
        let i = index >> 6;
        let mut t = target.unwrap_or_else(|| BitSet::with_bits(index + 1));
        if index >= t.0.len() * 64 {
            t.0.resize(i + 1, 0);
        }
        if value {
            t.0[i] |= 1u64 << (index & 63);
        } else {
            t.0[i] &= !(1u64 << (index & 63));
        }
        Some(t)
    }

    /// `BitSet.copy(s)`: null for an empty set.
    pub fn copy(s: &Option<BitSet>) -> Option<BitSet> {
        if BitSet::is_empty(s) { None } else { s.clone() }
    }

    /// `BitSet.equals(a, b)` (sizes may differ; extra words must be zero).
    pub fn equals(a: &Option<BitSet>, b: &Option<BitSet>) -> bool {
        let minlen = BitSet::size(a).min(BitSet::size(b)) >> 6;
        let wa = a.as_ref().map(|x| x.0.as_slice()).unwrap_or(&[]);
        let wb = b.as_ref().map(|x| x.0.as_slice()).unwrap_or(&[]);
        for i in 0..minlen {
            if wa[i] != wb[i] {
                return false;
            }
        }
        wa[minlen.min(wa.len())..].iter().all(|&w| w == 0) && wb[minlen.min(wb.len())..].iter().all(|&w| w == 0)
    }

    /// `BitSet.nextSetBit(s, i)`.
    pub fn next_set_bit(s: &Option<BitSet>, from: usize) -> Option<usize> {
        let s = s.as_ref()?;
        let mut j = from >> 6;
        if j >= s.0.len() {
            return None;
        }
        let mut value = s.0[j] & !((1u64 << (from & 63)).wrapping_sub(1));
        loop {
            if value != 0 {
                return Some((j << 6) + value.trailing_zeros() as usize);
            }
            j += 1;
            if j >= s.0.len() {
                return None;
            }
            value = s.0[j];
        }
    }
}

// Names table types (ASC util.Names).
pub const GET_NAMES: u8 = 0;
pub const SET_NAMES: u8 = 1;
pub const VAR_NAMES: u8 = 2;
pub const METHOD_NAMES: u8 = 3;
pub const LOCAL_METHOD_NAMES: u8 = 4;

pub fn names_type_from_kind(kind: i32) -> u8 {
    match kind {
        K_GET => GET_NAMES,
        K_SET => SET_NAMES,
        K_VAR => VAR_NAMES,
        _ => METHOD_NAMES,
    }
}

#[derive(Clone, Debug)]
pub struct NameEntry {
    pub name: Sym,
    pub ns: ObjId,
    pub ty: u8,
    pub slot: i32,
}

/// ASC `Names`: (name, namespace, kind) → slot id. Namespaces match by name and kind, not by
/// identity. Entries added by `putMask` have slot -1 and count only for `exist`.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub entries: Vec<NameEntry>,
    /// (name, type) → entry indices, most recent last.
    index: HashMap<(Sym, u8), Vec<u32>>,
}

impl Names {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entries for (name, type), most recent first (ASC's bucket order).
    pub fn bucket(&self, name: Sym, ty: u8) -> impl Iterator<Item = usize> + '_ {
        self.index.get(&(name, ty)).into_iter().flat_map(|v| v.iter().rev().map(|&i| i as usize))
    }

    pub fn enter(&mut self, name: Sym, ns: ObjId, ty: u8) -> usize {
        let id = self.entries.len();
        self.entries.push(NameEntry { name, ns, ty, slot: -1 });
        self.index.entry((name, ty)).or_default().push(id as u32);
        id
    }

    /// `containsKey(name, type)`: the first entry for the name has a slot.
    pub fn contains_key_any(&self, name: Sym, ty: u8) -> bool {
        match self.bucket(name, ty).next() {
            Some(i) => self.entries[i].slot != -1,
            None => false,
        }
    }

    pub fn exist(&self, name: Sym, ty: u8) -> bool {
        self.bucket(name, ty).next().is_some()
    }
}

// ASC token values used as lookup kinds (`Tokens.*_TOKEN`). ReferenceValue keeps the kind in a
// signed byte, so EMPTY_TOKEN (-133) comes back as 123.
pub const K_CONST: i32 = -65;
pub const K_GET: i32 = -79;
pub const K_NEW: i32 = -92;
pub const K_SET: i32 = -99;
pub const K_VAR: i32 = -112;
pub const K_EMPTY: i32 = -133;
