//! ActionBlockEmitter: property access (`GetProperty`, `SetProperty`, `DeleteProperty`,
//! `GetDescendants`, `DeleteDescendants`, `FindProperty`) and scope objects.

use super::*;

/// Which instruction a property access emits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Get,
    Set,
    Init,
    Delete,
    Descendants,
    DeleteDescendants,
}

impl Abe {
    /// The name index of `name` (`*` is the any-name, index 0).
    fn name_index(&mut self, cx: &Cx, name: Sym) -> i32 {
        if cx.strs.get(name) == [b'*' as u16] { 0 } else { self.utf8_sym(cx, name) }
    }

    /// QName when qualified by exactly one namespace, else a multiname over the set.
    fn name_ref(&mut self, cx: &mut Cx, name: Sym, qualifiers: &[ObjId], is_qualified: bool, is_attr: bool) -> i32 {
        let name_index = self.name_index(cx, name);
        if is_qualified && qualifiers.len() == 1 {
            let ns = self.add_namespace(cx, *qualifiers.last().unwrap());
            self.mn.add(factory::constant_qualified_name(name_index, ns, is_attr))
        } else {
            let set = self.make_namespace_set(cx, qualifiers);
            self.mn.add(factory::constant_multiname(name_index, set, is_attr))
        }
    }

    fn rt_late(&mut self, cx: &mut Cx, is_qualified: bool, is_attr: bool, used_def: &[ObjId], qualified_pop: i32, late_pop: i32) -> i32 {
        if is_qualified {
            let i = self.mn.add(factory::constant_runtime_qualified_late(is_attr));
            self.stack(qualified_pop);
            i
        } else {
            let set = self.make_namespace_set(cx, used_def);
            let i = self.mn.add(factory::constant_multiname_late(set, is_attr));
            self.stack(late_pop);
            i
        }
    }

    fn emit_op(&mut self, op: Op, is_super: bool, index: i32) {
        match op {
            Op::Get => {
                if is_super {
                    self.w_getsuper(index)
                } else {
                    self.w_getproperty(index)
                }
            }
            Op::Set | Op::Init => {
                if is_super {
                    self.w_setsuper(index)
                } else if op == Op::Init {
                    self.w_initproperty(index)
                } else {
                    self.w_setproperty(index)
                }
            }
            Op::Delete => {
                if !is_super {
                    self.w_delproperty(index)
                }
            }
            Op::Descendants => {
                if !is_super {
                    self.w_descendants(index)
                }
            }
            Op::DeleteDescendants => {
                if !is_super {
                    self.w_deletedescendants(index)
                }
            }
        }
    }

    fn begin(&mut self) {
        self.flush_debug_info();
        self.last_ip = self.ip();
    }

    // ---------------------------------------------------------------- runtime name and namespace

    /// `GetProperty(is_qualified, is_super, is_attr, used_def_namespaces)`.
    pub fn get_property_late(&mut self, cx: &mut Cx, is_qualified: bool, is_super: bool, is_attr: bool, used_def: &[ObjId]) {
        self.begin();
        let index = self.rt_late(cx, is_qualified, is_attr, used_def, -2, -1);
        self.emit_op(Op::Get, is_super, index);
        self.last_in = IKIND_OTHER;
    }

    /// `SetProperty(is_qualified, is_super, is_attr, used_def_namespaces, is_constinit)`.
    pub fn set_property_late(&mut self, cx: &mut Cx, is_qualified: bool, is_super: bool, is_attr: bool, used_def: &[ObjId], is_constinit: bool) {
        self.begin();
        let index = self.rt_late(cx, is_qualified, is_attr, used_def, -4, -3);
        self.emit_op(if is_constinit { Op::Init } else { Op::Set }, is_super, index);
        self.last_in = IKIND_OTHER;
    }

    /// `DeleteProperty(is_qualified, is_super, is_attr, used_def_namespaces)`.
    pub fn delete_property_late(&mut self, cx: &mut Cx, is_qualified: bool, is_super: bool, is_attr: bool, used_def: &[ObjId]) {
        self.begin();
        let index = self.rt_late(cx, is_qualified, is_attr, used_def, -2, -1);
        self.emit_op(Op::Delete, is_super, index);
        self.last_in = IKIND_OTHER;
    }

    /// `GetDescendants(is_qualified, is_attr, used_def_namespaces)`.
    pub fn get_descendants_late(&mut self, cx: &mut Cx, is_qualified: bool, is_attr: bool, used_def: &[ObjId]) {
        self.begin();
        let index = self.rt_late(cx, is_qualified, is_attr, used_def, -2, -1);
        self.w_descendants(index);
        self.last_in = IKIND_OTHER;
    }

    /// `FindProperty(is_strict, is_attr, is_qualified, used_def_namespaces)`.
    pub fn find_property_late(&mut self, cx: &mut Cx, is_strict: bool, is_attr: bool, is_qualified: bool, used_def: &[ObjId]) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.last_in = IKIND_OTHER;
        let index = self.rt_late(cx, is_qualified, is_attr, used_def, -2, -1);
        if is_strict {
            self.w_findpropstrict(index);
        } else {
            self.w_findproperty(index);
        }
    }

    // ---------------------------------------------------------------- runtime namespace

    fn rt_name(&mut self, cx: &Cx, name: Sym, is_attr: bool) -> i32 {
        let name_index = self.name_index(cx, name);
        self.mn.add(factory::constant_runtime_qualified_name(name_index, is_attr))
    }

    /// `GetProperty(name, is_super, is_attr)`.
    pub fn get_property_rt(&mut self, cx: &Cx, name: Sym, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.rt_name(cx, name, is_attr);
        self.emit_op(Op::Get, is_super, index);
        self.stack(-1);
        self.last_in = IKIND_OTHER;
    }

    /// `SetProperty(name, is_super, is_attr)`.
    pub fn set_property_rt(&mut self, cx: &Cx, name: Sym, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.rt_name(cx, name, is_attr);
        self.emit_op(Op::Set, is_super, index);
        self.stack(-3);
        self.last_in = IKIND_OTHER;
    }

    /// `DeleteProperty(name, is_super, is_attr)`.
    pub fn delete_property_rt(&mut self, cx: &Cx, name: Sym, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.rt_name(cx, name, is_attr);
        self.emit_op(Op::Delete, is_super, index);
        self.stack(-1);
        self.last_in = IKIND_OTHER;
    }

    /// `GetDescendants(name, is_super, is_attr)`.
    pub fn get_descendants_rt(&mut self, cx: &Cx, name: Sym, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.rt_name(cx, name, is_attr);
        self.emit_op(Op::Descendants, is_super, index);
        self.stack(-1);
        self.last_in = IKIND_OTHER;
    }

    /// `DeleteDescendants(name, is_super, is_attr)`.
    pub fn delete_descendants_rt(&mut self, cx: &Cx, name: Sym, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.rt_name(cx, name, is_attr);
        self.emit_op(Op::DeleteDescendants, is_super, index);
        self.stack(-1);
        self.last_in = IKIND_OTHER;
    }

    /// `FindProperty(name, is_strict, is_attr)`.
    pub fn find_property_rt(&mut self, cx: &Cx, name: Sym, is_strict: bool, is_attr: bool) {
        self.flush_debug_info();
        self.stack(-1);
        self.last_ip = self.ip();
        self.last_in = IKIND_OTHER;
        let index = self.rt_name(cx, name, is_attr);
        if is_strict {
            self.w_findpropstrict(index);
        } else {
            self.w_findproperty(index);
        }
    }

    // ---------------------------------------------------------------- compile-time names

    /// `GetProperty(name, qualifiers, is_qualified, is_super, is_attr)`.
    pub fn get_property(&mut self, cx: &mut Cx, name: Sym, qualifiers: &[ObjId], is_qualified: bool, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.name_ref(cx, name, qualifiers, is_qualified, is_attr);
        self.emit_op(Op::Get, is_super, index);
        self.last_in = IKIND_OTHER;
    }

    /// `SetProperty(name, qualifiers, is_qualified, is_super, is_attr, is_constinit)`.
    #[allow(clippy::too_many_arguments)]
    pub fn set_property(
        &mut self,
        cx: &mut Cx,
        name: Sym,
        qualifiers: &[ObjId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        is_constinit: bool,
    ) {
        self.begin();
        let index = self.name_ref(cx, name, qualifiers, is_qualified, is_attr);
        self.emit_op(if is_constinit { Op::Init } else { Op::Set }, is_super, index);
        self.stack(-2);
        self.last_in = IKIND_OTHER;
    }

    /// `DeleteProperty(name, qualifiers, is_qualified, is_super, is_attr)`.
    pub fn delete_property(&mut self, cx: &mut Cx, name: Sym, qualifiers: &[ObjId], is_qualified: bool, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.name_ref(cx, name, qualifiers, is_qualified, is_attr);
        self.emit_op(Op::Delete, is_super, index);
        self.last_in = IKIND_OTHER;
    }

    /// `GetDescendants(name, qualifiers, is_qualified, is_super, is_attr)`.
    pub fn get_descendants(&mut self, cx: &mut Cx, name: Sym, qualifiers: &[ObjId], is_qualified: bool, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.name_ref(cx, name, qualifiers, is_qualified, is_attr);
        self.emit_op(Op::Descendants, is_super, index);
        self.last_in = IKIND_OTHER;
    }

    /// `DeleteDescendants(name, qualifiers, is_qualified, is_super, is_attr)`.
    pub fn delete_descendants(&mut self, cx: &mut Cx, name: Sym, qualifiers: &[ObjId], is_qualified: bool, is_super: bool, is_attr: bool) {
        self.begin();
        let index = self.name_ref(cx, name, qualifiers, is_qualified, is_attr);
        self.emit_op(Op::DeleteDescendants, is_super, index);
        self.last_in = IKIND_OTHER;
    }

    /// `FindProperty(name, qualifiers, is_strict, is_qualified, is_attr)`.
    pub fn find_property(&mut self, cx: &mut Cx, name: Sym, qualifiers: &[ObjId], is_strict: bool, is_qualified: bool, is_attr: bool) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.last_in = IKIND_OTHER;
        let index = self.name_ref(cx, name, qualifiers, is_qualified, is_attr);
        if is_strict {
            self.w_findpropstrict(index);
        } else {
            self.w_findproperty(index);
        }
    }

    // ---------------------------------------------------------------- scope objects

    /// `GetGlobalScope()`.
    pub fn get_global_scope(&mut self) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.last_in = IKIND_PUSH;
        self.w_getglobalscope();
    }

    /// `GetBaseObject(scope_index)`.
    pub fn get_base_object(&mut self, scope_index: i32) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.last_in = IKIND_PUSH;
        self.w_getscopeobject(scope_index);
    }

    /// `GetScopeChain()` / `GetScopeOnTop()`: no code.
    pub fn get_scope_chain(&mut self) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
    }
}
