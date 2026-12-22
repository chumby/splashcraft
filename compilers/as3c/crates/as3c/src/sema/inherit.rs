//! FlowAnalyzer's static helpers that copy bindings between objects:
//! `inheritClassSlotsStatic` and `inheritSlots` / `inheritContextSlots`.

use super::builder::BuilderKind;
use super::cx::Cx;
use super::world::*;

impl Cx {
    /// `FlowAnalyzer.inheritClassSlotsStatic(cframe, iframe, baseType, cx)`.
    pub fn inherit_class_slots_static(&mut self, cframe: ObjId, iframe: ObjId, base_type: ObjId) {
        self.tdm(cframe).baseclass = Some(base_type);
        let baseobj = self.td(base_type).prototype.expect("base type without prototype");
        let basebui = self.o(baseobj).builder.filter(|&b| self.b(b).is_instance());
        let bui = self.o(iframe).builder.expect("instance builder");
        if let Some(bb) = basebui {
            let base_early = self.can_early_bind_bui(bb);
            let (bvo, bmo, bmc) = (self.b(bb).var_offset, self.b(bb).method_offset, self.b(bb).method_count);
            let bvc = self.o(baseobj).var_count;
            if let BuilderKind::Instance { can_early_bind, basebui, .. } = &mut self.bm(bui).kind {
                *can_early_bind = base_early;
                *basebui = Some(bb);
            }
            let b = self.bm(bui);
            b.var_offset = bvo + bvc;
            b.method_offset = bmo + bmc;
        }
        let classbui = self.o(cframe).builder.expect("class builder");
        let base_class_bui = self.td(cframe).baseclass.and_then(|bc| self.o(bc).builder).filter(|&b| self.b(b).is_class());
        if let BuilderKind::Class { basebui, .. } = &mut self.bm(classbui).kind {
            *basebui = base_class_bui;
        }
        if let Some(cb) = base_class_bui
            && let Some(cbb) = self.b(cb).basebui()
        {
            let v = self.b(cbb).is_intrinsic;
            self.bm(cb).is_intrinsic = v;
        }
        self.add_base_obj(iframe, baseobj);
        if !self.is_interface(cframe) && !self.is_interface(base_type) {
            let p = self.class_protected_namespace(cframe);
            let bp = self.class_protected_namespace(base_type);
            self.set_protected_namespaces(iframe, p, bp);
        }
    }

    fn can_early_bind_bui(&self, b: BuiId) -> bool {
        match &self.b(b).kind {
            BuilderKind::Instance { can_early_bind, .. } => *can_early_bind,
            _ => true,
        }
    }

    /// `((ClassBuilder)t.builder).protected_namespace`.
    pub fn class_protected_namespace(&self, t: ObjId) -> Option<ObjId> {
        match self.o(t).builder.map(|b| &self.b(b).kind) {
            Some(BuilderKind::Class { protected_namespace, .. }) => *protected_namespace,
            _ => None,
        }
    }

    pub fn class_static_protected_namespace(&self, t: ObjId) -> Option<ObjId> {
        match self.o(t).builder.map(|b| &self.b(b).kind) {
            Some(BuilderKind::Class { static_protected_namespace, .. }) => *static_protected_namespace,
            _ => None,
        }
    }

    /// `FlowAnalyzer.inheritSlots(baseobj, obj, obj.builder, cx, limitToContext)`.
    pub fn inherit_slots(&mut self, baseobj: ObjId, obj: ObjId, limit_to_context: bool) {
        let b = self.o(obj).builder.expect("builder");
        self.inherit_slots_with(baseobj, obj, b, limit_to_context);
    }

    /// `FlowAnalyzer.inheritSlots(baseobj, obj, bui, cx, limitToContext)`.
    pub fn inherit_slots_with(&mut self, baseobj: ObjId, obj: ObjId, bui: BuiId, limit_to_context: bool) {
        let basebui = self.o(baseobj).builder.expect("base builder");
        let Some(names) = self.o(baseobj).names.clone() else {
            return;
        };
        let pns = self.public_namespace();
        let mut i = 0;
        while i < names.entries.len() {
            let e = names.entries[i].clone();
            i += 1;
            let (name, ns) = (e.name, e.ns);
            match e.ty {
                GET_NAMES => {
                    let slot_id = self.get_slot_index(baseobj, K_GET, name, Some(ns));
                    let slot = self.get_slot(baseobj, slot_id);
                    let Some(slot) = slot else { continue };
                    if limit_to_context && let Some(d) = self.s(slot).declared_by {
                        let dctx = self.o(d).builder.map(|b| self.b(b).context_id);
                        if dctx != Some(self.b(basebui).context_id) {
                            continue;
                        }
                    }
                    let implicit_id = self.get_implicit_index(baseobj, slot_id, K_EMPTY);
                    if slot_id != implicit_id && !self.s(slot).is_variable() {
                        let call = self.get_slot(baseobj, implicit_id).expect("implied slot");
                        self.inherit_call(bui, obj, name, ns, slot, call);
                        continue;
                    }
                    if self.s(slot).is_variable() {
                        self.sm(slot).set_var_index(-1);
                        let index = self.s(slot).implies(K_EMPTY);
                        let call = self.get_slot(baseobj, index);
                        let index = self.s(slot).implies(K_NEW);
                        let ctor = self.get_slot(baseobj, index);
                        self.inherit_var(bui, obj, name, ns, slot);
                        if let Some(c) = call {
                            self.add_slot(obj, c);
                        }
                        if let Some(c) = ctor {
                            self.add_slot(obj, c);
                        }
                    }
                    if ns != pns {
                        continue;
                    }
                    self.inherit_get(bui, obj, name, ns, slot);
                }
                SET_NAMES => {
                    if ns != pns {
                        continue;
                    }
                    let slot_id = self.get_slot_index(baseobj, K_SET, name, Some(ns));
                    if let Some(slot) = self.get_slot(baseobj, slot_id) {
                        self.inherit_set(bui, obj, name, ns, slot);
                    }
                }
                _ => {}
            }
        }
    }
}
