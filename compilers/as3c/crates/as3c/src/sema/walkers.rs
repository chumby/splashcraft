//! ASC `InterfaceWalker` and `PrototypeWalker`.

use std::collections::VecDeque;

use super::builder::BuilderKind;
use super::cx::Cx;
use super::world::*;

/// `InterfaceWalker(startObj, superInterfaces)`: a breadth-first walk over the interfaces of a
/// type (base classes first), yielding each interface's prototype object once.
pub fn interface_walk_objs(cx: &Cx, start: ObjId, super_interfaces: bool) -> Vec<ObjId> {
    let first = if cx.is_type(start) { Some(start) } else { cx.o(start).ty.and_then(|t| cx.ti(t).ty) };
    let mut queue: VecDeque<Option<ObjId>> = VecDeque::new();
    queue.push_back(first);
    let mut seen: Vec<ObjId> = Vec::new();
    let mut out = Vec::new();
    let mut found_first = false;
    while let Some(t) = queue.pop_front() {
        // ASC would throw on a null entry; stop the walk there.
        let Some(t) = t else { break };
        let td = cx.td(t);
        if !td.resolved {
            continue;
        }
        let is_iface = cx.is_interface(t);
        if let Some(b) = td.baseclass
            && !is_iface
        {
            queue.push_back(Some(b));
        }
        if let Some(proto) = td.prototype
            && let Some(bui) = cx.o(proto).builder
            && let BuilderKind::Instance { interface_refs, .. } = &cx.b(bui).kind
            && (super_interfaces || !is_iface)
        {
            for &r in interface_refs {
                let v = cx.r(r).slot.and_then(|s| cx.s(s).obj_value());
                queue.push_back(v);
            }
        }
        if is_iface && !seen.contains(&t) {
            seen.push(t);
            if let Some(p) = td.prototype {
                // The constructor drops the first result when it is the start object itself.
                if !(!found_first && p == start) {
                    out.push(p);
                }
                found_first = true;
            }
        }
    }
    out
}

/// What `TypeValue.includes` needs: the TypeInfos of the interface prototypes.
pub fn interface_walk(cx: &Cx, ty: ObjId) -> Vec<TiId> {
    interface_walk_objs(cx, ty, true).into_iter().filter_map(|p| cx.o(p).ty).collect()
}
