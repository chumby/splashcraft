//! Port of ASC's `macromedia.abc.AbcParser` (with the `AbcData` views it reads through): turns
//! an imported ABC file into a `BinaryProgramNode` whose frame holds the script definitions,
//! plus `BinaryClassDefNode`s with their class and instance objects.
//!
//! As in ASC's command-line compiler (`parseAbc()`), only script-level variables, functions
//! and namespaces get definition nodes; classes get a class node with empty statements.

use std::collections::HashMap;

use super::Sema;
use super::builder::BuilderKind;
use super::intern::Sym;
use super::world::*;
use as3c_abc::model::{AbcFile, Multiname, Trait, TraitData, class_flag, kind, method_flag, trait_kind};
use as3c_syntax::ast::*;
use as3c_syntax::token::T;

/// ASC throws (and `parseAbc` returns null) on input it cannot handle.
#[derive(Debug)]
pub struct AbcError;

type R<T> = Result<T, AbcError>;

struct DefAndSlot {
    def: Option<NodeId>,
    slot: Option<SlotIdx>,
}

/// AbcData.BinaryMN.
#[derive(Clone, Debug)]
struct BinaryMN {
    is_type_name: bool,
    name_id: u32,
    ns_id: u32,
    ns_is_set: bool,
    base_mn: u32,
    params: Vec<u32>,
}

#[derive(Debug)]
pub struct AbcParser<'a> {
    abc: &'a AbcFile,
    strings: Vec<Sym>,
    fun_names: HashMap<Sym, i32>,
    clsdefs_sets: Vec<Vec<NodeId>>,
    region_name_stack: Vec<Sym>,
    ce_unresolved_sets: Vec<Vec<RefId>>,
    /// The context of this import (ASC's `cx2`).
    ctx: usize,
    /// `parseAbc(collectTopLevel, buildASTForClasses)`: both false for ASC's command line,
    /// both true for authoring (SWC scripts in the batch compiler).
    pub collect_top_level: bool,
    pub build_ast_for_classes: bool,
    program: Option<NodeId>,
}

const GO_TO_CTOR_DEFINITION_HELP: &str = "__go_to_ctor_definition_help";
const GO_TO_DEFINITION_HELP: &str = "__go_to_definition_help";

impl<'a> AbcParser<'a> {
    pub fn new(sema: &mut Sema, abc: &'a AbcFile, ctx: usize) -> AbcParser<'a> {
        let mut strings = vec![Sym::EMPTY];
        for s in &abc.cpool.strings {
            let units = as3c_abc::java::decode_utf8(s);
            strings.push(sema.cx.strs.intern16(&units));
        }
        AbcParser {
            abc,
            strings,
            fun_names: HashMap::new(),
            clsdefs_sets: Vec::new(),
            region_name_stack: Vec::new(),
            ce_unresolved_sets: Vec::new(),
            ctx,
            collect_top_level: false,
            build_ast_for_classes: false,
            program: None,
        }
    }

    fn string(&self, id: u32) -> R<Sym> {
        self.strings.get(id as usize).copied().ok_or(AbcError)
    }

    /// `parseAbc()`: the `ProgramNode` wrapping the `BinaryProgramNode`, or `None` where ASC
    /// would catch an exception and return null.
    pub fn parse_abc(&mut self, s: &mut Sema) -> Option<NodeId> {
        let saved_cur = s.cx.cur;
        s.cx.cur = self.ctx;
        let depth = s.cx.scopes.len();
        let r = self.parse_abc_inner(s);
        if r.is_err() {
            // Pop any scope pushed before the failure (ASC pops down to the global scope).
            while s.cx.scopes.len() > depth {
                s.cx.pop_scope();
            }
        }
        s.cx.cur = saved_cur;
        r.ok()
    }

    fn parse_abc_inner(&mut self, s: &mut Sema) -> R<NodeId> {
        let stmts = s.nf().statement_list_empty();
        let program = s.ast.add(Kind::BinaryProgram { statements: stmts }, 0);
        s.ast.set_pos_nonterminal(program, Some(stmts), -1);
        s.nodes.d(program).cx = Some(self.ctx);
        let b = s.cx.new_builder(BuilderKind::Global { is_in_package: true }, None);
        let nt = s.cx.no_type();
        let frame = s.cx.new_obj_built(b, Some(nt));
        s.nodes.program(program).frame = Some(frame);
        self.program = Some(program);
        s.cx.push_scope(frame);
        self.clsdefs_sets.push(Vec::new());
        self.ce_unresolved_sets.push(Vec::new());
        self.region_name_stack.push(Sym::EMPTY);

        for i in 0..self.abc.scripts.len() {
            self.parse_script(s, i, program)?;
        }

        let clsdefs = self.clsdefs_sets.pop().unwrap();
        let ce_unresolved = self.ce_unresolved_sets.pop().unwrap();
        {
            let pd = s.nodes.program(program);
            pd.clsdefs = clsdefs;
            pd.ce_unresolved = ce_unresolved;
        }
        self.region_name_stack.pop();
        s.cx.pop_scope();

        let list = s.nf().statement_list(program);
        let prog = s.ast.add(Kind::Program { statements: list, pkgdefs: Vec::new(), has_unnamed_package: false }, 0);
        s.ast.set_pos_nonterminal(prog, Some(list), -1);
        s.nodes.d(prog).cx = Some(self.ctx);
        Ok(prog)
    }

    fn parse_script(&mut self, s: &mut Sema, index: usize, program: NodeId) -> R<()> {
        let script = &self.abc.scripts[index];
        let Kind::BinaryProgram { statements } = *s.ast.kind(program) else { unreachable!() };
        let (top, cls) = (self.collect_top_level, self.build_ast_for_classes);
        self.parse_traits(s, &script.traits, statements, true, top, cls)
    }

    // ---------------------------------------------------------------- constant pool

    fn binary_mn(&self, index: u32) -> R<BinaryMN> {
        let mn = self.abc.cpool.multiname(index).ok_or(AbcError)?;
        Ok(match mn {
            Multiname::QName { ns, name, .. } => {
                BinaryMN { is_type_name: false, name_id: *name, ns_id: *ns, ns_is_set: false, base_mn: 0, params: Vec::new() }
            }
            Multiname::TypeName { base, params } => {
                BinaryMN { is_type_name: true, name_id: 0, ns_id: 0, ns_is_set: false, base_mn: *base, params: params.clone() }
            }
            Multiname::Multiname { name, ns_set, .. } => {
                BinaryMN { is_type_name: false, name_id: *name, ns_id: *ns_set, ns_is_set: true, base_mn: 0, params: Vec::new() }
            }
            _ => return Err(AbcError),
        })
    }

    fn get_namespace(&self, s: &mut Sema, id: u32) -> R<ObjId> {
        if id == 0 {
            return Ok(s.cx.any_namespace());
        }
        let ns = self.abc.cpool.namespace(id).ok_or(AbcError)?;
        let uri = self.string(ns.name)?;
        Ok(match ns.kind {
            kind::NAMESPACE => s.cx.get_namespace(uri, NS_PUBLIC),
            kind::PACKAGE_NS => {
                let n = s.cx.get_namespace(uri, NS_PUBLIC);
                s.cx.om(n).set_package(true);
                n
            }
            kind::PROTECTED_NS => s.cx.get_namespace(uri, NS_PROTECTED),
            kind::PACKAGE_INTERNAL_NS => s.cx.get_namespace(uri, NS_INTERNAL),
            kind::PRIVATE_NS => s.cx.get_namespace(uri, NS_PRIVATE),
            kind::EXPLICIT_NS => s.cx.get_namespace(uri, NS_EXPLICIT),
            kind::STATIC_PROTECTED_NS => s.cx.get_namespace(uri, NS_STATIC_PROTECTED),
            _ => return Err(AbcError),
        })
    }

    fn get_namespaces(&self, s: &mut Sema, set_id: u32) -> R<Vec<ObjId>> {
        let ids = self.abc.cpool.ns_set(set_id).ok_or(AbcError)?.to_vec();
        ids.into_iter().map(|i| self.get_namespace(s, i)).collect()
    }

    fn get_namespace_from_multiname(&self, s: &mut Sema, mn: &BinaryMN) -> R<ObjId> {
        if mn.ns_is_set {
            let set = self.get_namespaces(s, mn.ns_id)?;
            if set.len() > 1 {
                let mut ns: Option<ObjId> = None;
                for &t in &set {
                    let shorter = match ns {
                        None => true,
                        Some(n) => s.cx.strs.get(s.cx.o(t).name).len() < s.cx.strs.get(s.cx.o(n).name).len(),
                    };
                    if shorter {
                        ns = Some(t);
                    }
                }
                Ok(ns.unwrap())
            } else {
                set.first().copied().ok_or(AbcError)
            }
        } else {
            self.get_namespace(s, mn.ns_id)
        }
    }

    /// `getFullName(mn)`.
    fn get_full_name(&self, s: &mut Sema, mn: &BinaryMN) -> R<QName> {
        if mn.is_type_name {
            let base = self.binary_mn(mn.base_mn)?;
            let base_qn = self.get_full_name(s, &base)?;
            let mut params = Vec::new();
            for &p in &mn.params {
                let pm = self.binary_mn(p)?;
                params.push(self.get_full_name(s, &pm)?);
            }
            Ok(QName { ns: base_qn.ns, name: base_qn.name, params: Some(params) })
        } else {
            // ASC asserts a single namespace but, with assertions off, reads a namespace-set
            // index as a namespace index.
            let full = self.string(mn.name_id)?;
            let ns = self.get_namespace(s, mn.ns_id)?;
            Ok(s.cx.compute_qualified_name(Sym::EMPTY, full, ns, K_EMPTY))
        }
    }

    /// `getTypeFromQName(typeID)`.
    fn get_type_from_qname(&mut self, s: &mut Sema, type_id: u32) -> R<ObjId> {
        if type_id == 0 {
            return Ok(s.cx.no_type());
        }
        let mn = self.binary_mn(type_id)?;
        let typename = self.get_full_name(s, &mn)?;
        let full = s.cx.qname_sym(&typename);
        if let Some(b) = s.cx.builtin(full) {
            return Ok(b);
        }
        let ty = s.cx.get_type_value(&typename);
        if !s.cx.td(ty).resolved {
            let r = s.cx.new_ref(None, typename.name, typename.ns, K_GET);
            self.ce_unresolved_sets.last_mut().unwrap().push(r);
        }
        Ok(s.cx.get_type_value(&typename))
    }

    fn get_number(&self, id: u32, value_kind: u8) -> f64 {
        let cp = &self.abc.cpool;
        let at = |v: &[f64], i: u32| {
            if i == 0 { 0.0 } else { v.get(i as usize - 1).copied().unwrap_or(0.0) }
        };
        match value_kind {
            kind::INT => {
                if id == 0 {
                    0.0
                } else {
                    cp.ints.get(id as usize - 1).copied().unwrap_or(0) as f64
                }
            }
            kind::UINT => {
                if id == 0 {
                    0.0
                } else {
                    cp.uints.get(id as usize - 1).copied().unwrap_or(0) as f64
                }
            }
            kind::DOUBLE => at(&cp.doubles, id),
            _ => 0.0,
        }
    }

    // ---------------------------------------------------------------- traits

    fn parse_traits(
        &mut self,
        s: &mut Sema,
        traits: &[Trait],
        statements: NodeId,
        build_ast: bool,
        collect_top_level: bool,
        build_ast_for_classes: bool,
    ) -> R<()> {
        for t in traits {
            let mn = self.binary_mn(t.name)?;
            let name = self.string(mn.name_id)?;
            let ns = self.get_namespace_from_multiname(s, &mn)?;
            let d = match (&t.data, t.tag()) {
                (TraitData::Slot { slot_id, type_name, value_index, value_kind }, trait_kind::SLOT | trait_kind::CONST) => {
                    let d = self.slot_trait(s, name, ns, *slot_id, *type_name, *value_index, *value_kind, t.tag() == trait_kind::CONST, build_ast)?;
                    if build_ast && let Some(def) = d.def {
                        s.ast.list_items_mut(statements).unwrap().push(def);
                    }
                    Some(d)
                }
                (TraitData::Method { disp_id, method }, trait_kind::METHOD | trait_kind::GETTER | trait_kind::SETTER) => {
                    let d = self.method_trait(s, name, ns, *disp_id, *method, t.attrs(), t.tag(), build_ast)?;
                    if build_ast && let Some(def) = d.def {
                        s.ast.list_items_mut(statements).unwrap().push(def);
                    }
                    Some(d)
                }
                (TraitData::Class { slot_id, class }, trait_kind::CLASS) => self.class_trait(s, name, ns, *slot_id, *class, build_ast_for_classes)?,
                _ => None,
            };
            // `prog.toplevelDefinitions.add(new QName(ns, name))` for slots, methods and classes.
            if collect_top_level
                && matches!(
                    t.tag(),
                    trait_kind::SLOT | trait_kind::CONST | trait_kind::METHOD | trait_kind::GETTER | trait_kind::SETTER | trait_kind::CLASS
                )
                && let Some(p) = self.program
            {
                s.nodes.program(p).toplevel_definitions.push(QName::new(ns, name));
            }
            if t.kind & (trait_kind::FLAG_METADATA) != 0
                && let Some(d) = d
            {
                for &mi in &t.metadata {
                    let (meta_node, md) = self.parse_metadata_info(s, mi)?;
                    if let Some(def) = d.def {
                        s.nodes.d(meta_node).metadata_def = Some(def);
                        s.nodes.d(def).metadata_nodes.push(meta_node);
                        if build_ast {
                            s.ast.list_items_mut(statements).unwrap().push(meta_node);
                        }
                    }
                    if let Some(slot) = d.slot {
                        let id = s.cx.str(md.id);
                        if id != GO_TO_CTOR_DEFINITION_HELP && id != GO_TO_DEFINITION_HELP {
                            s.cx.sm(slot).add_metadata(md);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn parse_metadata_info(&self, s: &mut Sema, index: u32) -> R<(NodeId, MetaData)> {
        let m = self.abc.metadata.get(index as usize).ok_or(AbcError)?;
        let id = self.string(m.name)?;
        let mut values = Vec::new();
        for &(k, v) in &m.items {
            let value = self.string(v)?;
            values.push((if k == 0 { None } else { Some(self.string(k)?) }, value));
        }
        let md = MetaData { id, values };
        let node = s.nf().meta_data();
        s.nodes.d(node).metadata = Some(md.clone());
        Ok((node, md))
    }

    fn identifier_node(&self, s: &mut Sema, simple: Sym, ns: Option<ObjId>) -> NodeId {
        let n = s.cx.str(simple);
        let id = s.nf().identifier(&n);
        let r = s.cx.new_ref(None, simple, ns, K_GET);
        s.nodes.d(id).r = Some(r);
        id
    }

    fn attribute_list(&self, s: &mut Sema, is_final: bool, is_override: bool, is_dynamic: bool, ns: Option<ObjId>, builder: BuiId) -> NodeId {
        let lit = s.nf().literal_string(&[]);
        let attr = s.nf().attribute_list(lit);
        let is_class = s.cx.b(builder).is_class();
        let classname_ns = s.cx.b(builder).classname.as_ref().and_then(|q| q.ns);
        let pns = s.cx.public_namespace();
        let a = s.nodes.attrs(attr);
        a.has_final = is_final;
        a.has_override = is_override;
        a.has_dynamic = is_dynamic;
        if is_class {
            a.has_static = true;
        }
        let Some(ns) = ns else { return attr };
        let o = s.cx.o(ns);
        let a = s.nodes.attrs(attr);
        if ns == pns || (o.ns_kind() == NS_PUBLIC && o.is_package()) {
            a.has_public = true;
        } else if o.is_internal() {
            a.has_internal = true;
        } else if o.is_protected() {
            a.has_protected = true;
        } else if o.is_private() {
            a.has_private = true;
        } else if classname_ns == Some(ns) {
            a.has_public = true;
        } else {
            a.namespaces.push(ns);
        }
        attr
    }

    fn member_expr_from_mn(&mut self, s: &mut Sema, mn: &BinaryMN) -> R<NodeId> {
        let type_name = self.get_full_name(s, mn)?;
        if type_name.params.is_some() {
            let base_id = self.identifier_node(s, type_name.name, type_name.ns);
            let p0 = self.binary_mn(*mn.params.first().ok_or(AbcError)?)?;
            let param_node = self.member_expr_from_mn(s, &p0)?;
            let list = s.nf().list(None, param_node);
            let apply = s.nf().apply_type_on_identifier(base_id, list);
            let type_expr = s.nf().member_expression(None, apply);
            let r = s.nodes.r(base_id).unwrap();
            s.nodes.d(type_expr).r = Some(r);
            let pr = s.nodes.r(param_node).unwrap();
            s.cx.add_type_param(r, pr);
            Ok(type_expr)
        } else {
            let id = self.identifier_node(s, type_name.name, type_name.ns);
            let get = s.nf().get_expression(id);
            let type_expr = s.nf().member_expression(None, get);
            let r = s.nodes.r(id);
            s.nodes.d(type_expr).r = r;
            Ok(type_expr)
        }
    }

    fn get_init_value_node(&self, s: &mut Sema, value_id: u32, value_kind: u8) -> R<NodeId> {
        Ok(match value_kind {
            0 => {
                // CONSTANT_Void (0) — `void 0`
                let z = s.nf().literal_number("0");
                s.nf().unary(T::Void, z)
            }
            kind::INT | kind::UINT | kind::DOUBLE => {
                let v = self.get_number(value_id, value_kind);
                let st = as3c_abc::java::double_to_string(v);
                s.nf().literal_number(&st)
            }
            kind::DECIMAL => s.nf().literal_number("0"),
            kind::TRUE => s.nf().literal_boolean(true),
            kind::FALSE => s.nf().literal_boolean(false),
            kind::UTF8 => {
                let st = self.string(value_id)?;
                let units = s.cx.strs.get(st).to_vec();
                s.nf().literal_string(&units)
            }
            kind::NULL => s.nf().literal_null(),
            kind::NAMESPACE => {
                let ns = self.get_namespace(s, value_id)?;
                let units = s.cx.strs.get(s.cx.o(ns).name).to_vec();
                s.nf().literal_string(&units)
            }
            _ => s.nf().literal_string(&[]),
        })
    }

    fn get_init_value(&self, s: &mut Sema, value_id: u32, value_kind: u8) -> R<Option<ObjId>> {
        Ok(match value_kind {
            0 => {
                let vt = s.cx.void_type();
                s.cx.td(vt).prototype
            }
            kind::INT => {
                let v = self.get_number(value_id, value_kind);
                let st = s.cx.intern(&as3c_abc::java::double_to_string(v));
                let it = s.cx.int_type();
                Some(s.cx.new_obj_value(st, Some(it)))
            }
            kind::UINT => {
                let v = self.get_number(value_id, value_kind);
                let st = s.cx.intern(&as3c_abc::java::double_to_string(v));
                let ut = s.cx.uint_type();
                Some(s.cx.new_obj_value(st, Some(ut)))
            }
            kind::DOUBLE => {
                let v = self.get_number(value_id, value_kind);
                let st = s.cx.intern(&as3c_abc::java::double_to_string(v));
                let dt = s.cx.double_type();
                Some(s.cx.new_obj_value(st, Some(dt)))
            }
            kind::DECIMAL => {
                // es4_numerics is off for AVM2 targets, so there is no decimal type.
                let z = s.cx.intern("0");
                let dt = s.cx.decimal_type();
                Some(s.cx.new_obj_value(z, dt))
            }
            kind::TRUE => Some(s.cx.boolean_true()),
            kind::FALSE => Some(s.cx.boolean_false()),
            kind::UTF8 => {
                let st = self.string(value_id)?;
                let stt = s.cx.string_type();
                Some(s.cx.new_obj_value(st, Some(stt)))
            }
            kind::NULL => {
                let nt = s.cx.null_type();
                s.cx.td(nt).prototype
            }
            kind::NAMESPACE => Some(self.get_namespace(s, value_id)?),
            _ => None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn slot_trait(
        &mut self,
        s: &mut Sema,
        name: Sym,
        ns: ObjId,
        _slot_id: u32,
        type_id: u32,
        value_id: u32,
        value_kind: u8,
        is_const: bool,
        build_ast: bool,
    ) -> R<DefAndSlot> {
        let obj = s.cx.scope();
        let ty = self.get_type_from_qname(s, type_id)?;
        let var_id = s.cx.bui_variable(obj);
        let slot_id = s.cx.explicit_var(obj, name, &[ns], Some(ty), -1, -1, var_id);
        let slot = s.cx.get_slot(obj, slot_id).ok_or(AbcError)?;
        s.cx.sm(slot).set_const(is_const);
        s.cx.sm(slot).set_imported(true);
        let mut ret = DefAndSlot { def: None, slot: Some(slot) };
        let (mut id, mut attr) = (None, None);
        if build_ast {
            id = Some(self.identifier_node(s, name, Some(ns)));
            let b = s.cx.o(obj).builder.unwrap();
            attr = Some(self.attribute_list(s, false, false, false, Some(ns), b));
        }
        if value_kind == kind::NAMESPACE {
            let ns_value = self.get_namespace(s, value_id)?;
            s.cx.sm(slot).set_value(Some(Value::Obj(ns_value)));
            s.cx.sm(slot).set_const(true);
            if build_ast {
                let units = s.cx.strs.get(s.cx.o(ns_value).name).to_vec();
                let lit = s.nf().literal_string(&units);
                ret.def = Some(s.nf().namespace_definition(attr, id.unwrap(), Some(lit)));
            }
            return Ok(ret);
        }
        if value_id != 0 {
            let v = self.get_init_value(s, value_id, value_kind)?;
            s.cx.sm(slot).set_value(v.map(Value::Obj));
        }
        if build_ast {
            let mut type_expr = None;
            if type_id != 0 {
                let t = self.binary_mn(type_id)?;
                type_expr = Some(self.member_expr_from_mn(s, &t)?);
            }
            let init = self.get_init_value_node(s, value_id, value_kind)?;
            let ty_node = s.nf().typed_identifier(id.unwrap(), type_expr);
            let tok = if is_const { T::Const } else { T::Var };
            let bind = s.nf().variable_binding(attr, tok, ty_node, Some(init));
            let idr = s.nodes.r(id.unwrap());
            s.nodes.d(bind).r = idr;
            if let Some(te) = type_expr {
                let tr = s.nodes.r(te);
                s.nodes.d(bind).typeref = tr;
            }
            let list = s.nf().list(None, bind);
            ret.def = Some(s.nf().variable_definition(attr, tok, list));
        }
        Ok(ret)
    }

    #[allow(clippy::too_many_arguments)]
    fn method_trait(
        &mut self,
        s: &mut Sema,
        method_name: Sym,
        ns: ObjId,
        _disp_id: u32,
        meth_info: u32,
        attrs: u8,
        tag: u8,
        build_ast: bool,
    ) -> R<DefAndSlot> {
        let obj = s.cx.scope();
        let is_final = attrs & 0x01 != 0;
        let is_override = attrs & 0x02 != 0;
        let names = [ns];
        let b = s.cx.o(obj).builder.unwrap();
        let method_id = s.cx.bui_method(b, obj, method_name, &names, false);
        let nt = s.cx.no_type();
        let method_slot = match tag {
            trait_kind::SETTER => s.cx.explicit_set(obj, method_name, &names, Some(nt), is_final, is_override, -1, method_id),
            trait_kind::GETTER => s.cx.explicit_get(obj, method_name, &names, Some(nt), is_final, is_override, -1, method_id, -1),
            _ => s.cx.explicit_call(obj, method_name, &names, Some(nt), is_final, is_override, -1, method_id, -1),
        };
        let func = self.get_function_object(s);
        let slot = s.cx.get_slot(obj, method_slot).ok_or(AbcError)?;
        s.cx.sm(slot).set_value(Some(Value::Obj(func)));
        s.cx.sm(slot).set_imported(true);

        let num = self.fun_names.entry(method_name).or_insert(0);
        let internal = format!("{}${}", s.cx.str(method_name), num);
        *num += 1;
        let slot_id = s.cx.get_implicit_index(obj, method_slot, K_EMPTY);
        let implied = s.cx.get_slot(obj, slot_id).ok_or(AbcError)?;
        s.cx.sm(implied).set_imported(true);
        let isym = s.cx.intern(&internal);
        s.cx.sm(implied).set_method_name(isym);
        let ret_slot = implied;

        let function_kind = match tag {
            trait_kind::GETTER => T::Get,
            trait_kind::SETTER => T::Set,
            _ => T::Empty,
        };
        let m = self.abc.methods.get(meth_info as usize).ok_or(AbcError)?.clone();
        let param_count = m.params.len();
        let mut optional_nodes: Vec<NodeId> = Vec::new();
        let mut optional_count = 0;
        if m.flags & method_flag::HAS_OPTIONAL != 0 {
            if build_ast {
                for &(vi, vk) in &m.optional {
                    optional_nodes.push(self.get_init_value_node(s, vi, vk)?);
                }
            }
            optional_count = m.optional.len();
        }
        let param_names: Vec<u32> = if m.flags & method_flag::HAS_PARAM_NAMES != 0 { m.param_names.clone() } else { Vec::new() };
        let rt = self.get_type_from_qname(s, m.return_type)?;
        let rti = s.cx.default_type_info(rt);
        s.cx.sm(implied).set_type(Some(rti));
        let mut param_list = None;
        let mut param_types = Vec::new();
        let mut decl_styles = Vec::new();
        let mut cur_optional = 0;
        for i in 0..param_count {
            let mut param = None;
            if build_ast {
                let type_mn = if m.params[i] != 0 { Some(self.binary_mn(m.params[i])?) } else { None };
                let simple = if i < param_names.len() { self.string(param_names[i])? } else { s.cx.intern(&format!("param{}", i + 1)) };
                let p = self.parameter_node(s, simple, type_mn.as_ref())?;
                param_list = Some(s.nf().parameter_list(param_list, p));
                param = Some(p);
            }
            let pt = self.get_type_from_qname(s, m.params[i])?;
            param_types.push(s.cx.default_type_info(pt));
            if i + optional_count >= param_count {
                if build_ast {
                    let init = optional_nodes.get(cur_optional).copied();
                    cur_optional += 1;
                    if let Kind::Parameter { init: pi, .. } = s.ast.kind_mut(param.unwrap()) {
                        *pi = init;
                    }
                }
                decl_styles.push(PARAM_OPTIONAL);
            } else {
                decl_styles.push(PARAM_REQUIRED);
            }
        }
        if m.flags & method_flag::NEED_REST != 0 {
            if build_ast {
                let rest = s.cx.intern("rest");
                let at = s.cx.array_type();
                let aq = s.cx.td(at).qname.clone().unwrap();
                let pns = s.cx.public_namespace();
                let id = self.identifier_node(s, rest, Some(pns));
                let r = s.nodes.r(id).unwrap();
                let tid = self.identifier_node(s, aq.name, aq.ns);
                let get = s.nf().get_expression(tid);
                let ptype = s.nf().member_expression(None, get);
                let p = s.nf().parameter(id, Some(ptype), None, true);
                let tr = s.nodes.r(tid);
                s.nodes.d(p).typeref = tr;
                s.nodes.d(p).r = Some(r);
                param_list = Some(s.nf().parameter_list(param_list, p));
            }
            let at = s.cx.array_type();
            param_types.push(s.cx.default_type_info(at));
            decl_styles.push(PARAM_REST);
        }
        if !param_types.is_empty() {
            s.cx.sm(implied).types = Some(param_types);
            s.cx.sm(implied).set_decl_styles(Some(decl_styles));
        } else {
            let vt = s.cx.void_type();
            let vti = s.cx.default_type_info(vt);
            s.cx.sm(implied).types = Some(vec![vti]);
            s.cx.sm(implied).add_decl_style(PARAM_VOID);
        }
        let mut def = None;
        if build_ast {
            let mut ret_node = None;
            if m.return_type != 0 {
                let rmn = self.binary_mn(m.return_type)?;
                ret_node = Some(self.member_expr_from_mn(s, &rmn)?);
            }
            let fsn = s.nf().function_signature(param_list, ret_node);
            if let Some(rn) = ret_node {
                let tr = s.nodes.r(rn);
                s.nodes.d(fsn).typeref = tr;
            }
            let id = self.identifier_node(s, method_name, Some(ns));
            let fcn = s.nf().function_common_imported(id, fsn);
            s.nodes.d(fcn).fun_kind = Some(token_value(function_kind));
            let idr = s.nodes.r(id);
            s.nodes.d(fcn).r = idr;
            s.nodes.d(fcn).cx = Some(self.ctx);
            let fname = s.nf().function_name(function_kind, id);
            let attr = self.attribute_list(s, is_final, is_override, false, Some(ns), b);
            let fdn = s.nf().binary_function_definition(Some(attr), fname, fcn);
            s.nodes.d(fdn).cx = Some(self.ctx);
            def = Some(fdn);
        }
        Ok(DefAndSlot { def, slot: Some(ret_slot) })
    }

    fn parameter_node(&mut self, s: &mut Sema, simple: Sym, type_mn: Option<&BinaryMN>) -> R<NodeId> {
        let pns = s.cx.public_namespace();
        let id = self.identifier_node(s, simple, Some(pns));
        let mut ptype = None;
        if let Some(t) = type_mn {
            ptype = Some(self.member_expr_from_mn(s, t)?);
        }
        let p = s.nf().parameter(id, ptype, None, false);
        if let Some(pt) = ptype {
            let tr = s.nodes.r(pt);
            s.nodes.d(p).typeref = tr;
        }
        let idr = s.nodes.r(id);
        s.nodes.d(p).r = idr;
        Ok(p)
    }

    fn get_function_object(&self, s: &mut Sema) -> ObjId {
        if let Some(f) = s.cx.dummy_func {
            return f;
        }
        let b = s.cx.new_builder(BuilderKind::Function, None);
        let ft = s.cx.function_type();
        let f = s.cx.new_obj_built(b, Some(ft));
        s.cx.dummy_func = Some(f);
        f
    }

    fn class_trait(&mut self, s: &mut Sema, class_name: Sym, ns: ObjId, _slot_id: u32, class_id: u32, build_ast: bool) -> R<Option<DefAndSlot>> {
        if class_id as usize >= self.abc.classes.len() {
            return Ok(None);
        }
        let mut ns = ns;
        let current_scope = s.cx.scope();
        let region_name = *self.region_name_stack.last().unwrap();
        if !s.cx.strs.get(region_name).is_empty() {
            let slash = s.cx.intern("/");
            let nsn = s.cx.o(ns).name;
            let full = s.cx.strs.concat(&[region_name, slash, nsn]);
            ns = s.cx.get_namespace(full, NS_PUBLIC);
        }
        let iinfo = self.abc.instances[class_id as usize].clone();
        let instance_mn = self.binary_mn(iinfo.name)?;
        let full_name = self.get_full_name(s, &instance_mn)?;
        let full_name_string = s.cx.qname_sym(&full_name);
        let super_id = iinfo.super_name;
        let has_super = super_id != 0;
        let mut super_name = None;
        let mut simple_super_name = Sym::EMPTY;
        let mut super_namespace = None;
        if has_super {
            let smn = self.binary_mn(super_id)?;
            super_namespace = Some(self.get_namespace(s, smn.ns_id)?);
            super_name = Some(self.get_full_name(s, &smn)?);
            simple_super_name = self.string(smn.name_id)?;
        }
        let flags = iinfo.flags;
        let mut interface_nodes = None;
        let mut interface_values = Vec::new();
        for &int_index in &iinfo.interfaces {
            let imn = self.binary_mn(int_index)?;
            let simple = self.string(imn.name_id)?;
            let nss = if imn.ns_is_set { self.get_namespaces(s, imn.ns_id)? } else { vec![self.get_namespace(s, imn.ns_id)?] };
            let n = s.cx.str(simple);
            let ident = s.nf().identifier(&n);
            let r = s.cx.new_ref_vec(None, simple, nss, K_GET);
            s.nodes.d(ident).r = Some(r);
            let get = s.nf().get_expression(ident);
            let inode = s.nf().member_expression(None, get);
            s.nodes.d(inode).r = Some(r);
            interface_nodes = Some(s.nf().list(interface_nodes, inode));
            interface_values.push(Some(Value::Ref(r)));
        }
        if let Some(l) = interface_nodes {
            s.nodes.d(l).values = interface_values;
        }
        let is_final = flags & class_flag::FINAL != 0;
        let is_dynamic = flags & class_flag::SEALED == 0;
        let is_interface = flags & class_flag::INTERFACE != 0;
        let cn = s.cx.str(class_name);
        let id_node = s.nf().identifier(&cn);
        let idr = s.cx.new_ref(None, class_name, Some(ns), K_GET);
        s.nodes.d(id_node).r = Some(idr);
        let cs_bui = s.cx.o(current_scope).builder.unwrap();
        let attr = self.attribute_list(s, is_final, false, is_dynamic, Some(ns), cs_bui);
        let stmt_list = s.nf().statement_list_empty();
        let cdn = s.nf().binary_class_definition(Some(attr), id_node, stmt_list, is_interface);
        if let Kind::ClassDefinition { interfaces, .. } = s.ast.kind_mut(cdn) {
            *interfaces = interface_nodes;
        }
        s.nodes.d(cdn).r = Some(idr);
        s.nodes.d(cdn).cx = Some(self.ctx);
        let pns = s.cx.public_namespace();
        let prot = s.cx.get_namespace(full_name_string, NS_PROTECTED);
        let sprot = s.cx.get_namespace(full_name_string, NS_STATIC_PROTECTED);
        let priv_ = s.cx.get_namespace(full_name_string, NS_PRIVATE);
        let fns = full_name.ns.unwrap();
        let fnsn = s.cx.o(fns).name;
        let def_ns = s.cx.get_namespace(fnsn, NS_INTERNAL);
        {
            let c = s.nodes.class(cdn);
            c.public_namespace = Some(pns);
            c.protected_namespace = Some(prot);
            c.static_protected_namespace = Some(sprot);
            c.private_namespace = Some(priv_);
            c.default_namespace = Some(def_ns);
        }
        let (cframe, iframe) = if let Some(b) = s.cx.builtin(full_name_string) {
            (b, s.cx.td(b).prototype.unwrap())
        } else {
            let cb = s.cx.new_builder(BuilderKind::class(prot, sprot), Some(full_name.clone()));
            let cframe = s.cx.define_type_value(cb, full_name.clone(), TYPE_OBJECT);
            let ib = s.cx.new_builder(BuilderKind::instance(), Some(full_name.clone()));
            if let BuilderKind::Instance { can_early_bind, .. } = &mut s.cx.bm(ib).kind {
                *can_early_bind = false;
            }
            let iframe = s.cx.new_obj_built(ib, Some(cframe));
            s.cx.tdm(cframe).prototype = Some(iframe);
            let c = s.nodes.class(cdn);
            c.debug_name = Some(s.cx.str(full_name_string));
            c.owns_cframe = true;
            (cframe, iframe)
        };
        {
            let c = s.nodes.class(cdn);
            c.cframe = Some(cframe);
            c.iframe = Some(iframe);
        }
        let cfb = s.cx.o(cframe).builder.unwrap();
        let ifb = s.cx.o(iframe).builder.unwrap();
        if is_interface && let BuilderKind::Class { is_interface: ii, .. } = &mut s.cx.bm(cfb).kind {
            *ii = true;
        }
        s.cx.bm(cfb).is_dynamic = is_dynamic;
        s.cx.bm(ifb).is_dynamic = is_dynamic;
        s.cx.bm(cfb).is_final = is_final;
        s.cx.bm(ifb).is_final = is_final;
        self.clsdefs_sets.last_mut().unwrap().push(cdn);

        if has_super {
            let super_name = super_name.unwrap();
            let sname = s.cx.qname_sym(&super_name);
            let sn = s.cx.str(sname);
            let lit = s.nf().literal_string(&sn.encode_utf16().collect::<Vec<_>>());
            if let Kind::ClassDefinition { baseclass, .. } = s.ast.kind_mut(cdn) {
                *baseclass = Some(lit);
            }
            if let Some(st) = s.cx.builtin(sname) {
                s.cx.tdm(cframe).baseclass = Some(st);
                let br = s.cx.new_ref(None, sname, Some(pns), K_GET);
                s.nodes.class(cdn).baseref = Some(br);
            } else {
                let br = s.cx.new_ref(None, simple_super_name, super_namespace, K_GET);
                s.nodes.class(cdn).baseref = Some(br);
                s.cx.ref_slot(br);
                let st = self.get_type_from_qname(s, super_id)?;
                s.cx.tdm(cframe).baseclass = Some(st);
            }
        } else if Some(cframe) != Some(s.cx.object_type()) {
            let oid = s.nf().identifier("Object");
            let get = s.nf().get_expression(oid);
            let me = s.nf().member_expression(None, get);
            if let Kind::ClassDefinition { baseclass, .. } = s.ast.kind_mut(cdn) {
                *baseclass = Some(me);
            }
            let ot = s.cx.object_type();
            s.cx.tdm(cframe).baseclass = Some(ot);
        } else {
            if let Kind::ClassDefinition { baseclass, .. } = s.ast.kind_mut(cdn) {
                *baseclass = None;
            }
            s.cx.tdm(cframe).baseclass = None;
        }

        let var_id = s.cx.bui_variable(current_scope);
        let tt = s.cx.type_type();
        let slot_id = s.cx.explicit_var_1(current_scope, class_name, ns, Some(tt), -1, -1, var_id);
        let slot = s.cx.get_slot(current_scope, slot_id).ok_or(AbcError)?;
        s.cx.sm(slot).set_value(Some(Value::Obj(cframe)));
        s.cx.sm(slot).set_imported(true);
        s.cx.sm(slot).set_const(true);
        s.cx.implicit_call(current_scope, slot_id, Some(cframe), CALL_METHOD, -1, -1);
        s.cx.implicit_construct(current_scope, slot_id, Some(cframe), CALL_METHOD, -1, -1);
        if is_interface {
            if let BuilderKind::Class { is_interface: ii, .. } = &mut s.cx.bm(cfb).kind {
                *ii = true;
            }
            s.cx.sm(slot).impl_node = Some(cdn);
        }

        self.clsdefs_sets.push(Vec::new());
        self.region_name_stack.push(full_name_string);
        s.cx.push_static_class_scopes(cframe);
        {
            s.cx.push_scope(iframe);
            let instance_stmts = s.nf().statement_list_empty();
            self.parse_traits(s, &iinfo.traits, instance_stmts, build_ast, false, build_ast)?;
            let mut inits: Vec<NodeId> = s.ast.list_items(instance_stmts).to_vec();
            let construct = s.cx.intern("$construct");
            let d = self.method_trait(s, construct, pns, 0, iinfo.iinit, 0, trait_kind::METHOD, build_ast)?;
            if build_ast && let Some(def) = d.def {
                inits.push(def);
            }
            s.nodes.class(cdn).instanceinits = inits;
            let implied_idx = s.cx.get_implicit_index(current_scope, slot_id, K_NEW);
            if let Some(class_slot) = s.cx.get_slot(current_scope, implied_idx)
                && let Some(ds) = d.slot
            {
                let types = s.cx.s(ds).types.clone();
                let styles = s.cx.s(ds).decl_styles().cloned();
                s.cx.sm(class_slot).types = types;
                s.cx.sm(class_slot).set_decl_styles(styles);
            }
            s.cx.pop_scope();
            let cinfo = self.abc.classes[class_id as usize].clone();
            self.parse_traits(s, &cinfo.traits, stmt_list, build_ast, false, build_ast)?;
        }
        s.cx.pop_static_class_scopes(cframe);
        // ASC drops the nested list (it is never stored on the class node).
        self.clsdefs_sets.pop();
        self.region_name_stack.pop();
        Ok(Some(DefAndSlot { def: Some(cdn), slot: Some(slot) }))
    }
}

/// ASC's numeric value for the tokens semantics stores as ints.
pub fn token_value(t: T) -> i32 {
    match t {
        T::Get => K_GET,
        T::Set => K_SET,
        T::Var => K_VAR,
        T::Const => K_CONST,
        T::New => K_NEW,
        _ => K_EMPTY,
    }
}
