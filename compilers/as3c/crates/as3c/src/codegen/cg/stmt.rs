//! CodeGenerator: control flow statements.

use super::*;

impl CodeGenerator<'_> {
    /// The comparison a condition (`[…, ]coerce(a op b)` or `[…, ]a op b`) ends with, if any.
    fn condition_binary(&self, s: &Sema, expr: NodeId) -> Option<NodeId> {
        let Kind::List { items } = s.ast.kind(expr) else { return None };
        let last = *items.last()?;
        let b = match *s.ast.kind(last) {
            Kind::Coerce { expr, .. } => expr,
            _ => last,
        };
        if matches!(s.ast.kind(b), Kind::Binary { .. }) { Some(b) } else { None }
    }

    fn binary_method_id(&self, s: &Sema, b: NodeId) -> i32 {
        match self.cd(b).and_then(|d| d.slot) {
            Some(sl) => s.cx.s(sl).method_id(),
            None => -1,
        }
    }

    /// `If(cx, expr)`: branch past the then-part when the condition is false.
    pub(super) fn if_cond(&mut self, s: &mut Sema, expr: NodeId) {
        let ben = self.condition_binary(s, expr);
        let mut kind = IF_false;
        if let Some(b) = ben {
            kind = match self.binary_method_id(s, b) {
                BINARY_LessThanOp => IF_nlt,
                BINARY_GreaterThanOp => IF_ngt,
                BINARY_LessThanOrEqualOp => IF_nle,
                BINARY_GreaterThanOrEqualOp => IF_nge,
                BINARY_EqualsOp_II | BINARY_EqualsOp => IF_ne,
                BINARY_NotEqualsOp_II | BINARY_NotEqualsOp => IF_eq,
                BINARY_StrictEqualsOp_II | BINARY_StrictEqualsOp => IF_strictne,
                BINARY_StrictNotEqualsOp_II | BINARY_StrictNotEqualsOp => IF_stricteq,
                _ => IF_false,
            };
        }
        if kind != IF_false
            && let Some(b) = ben
            && let Kind::Binary { lhs, rhs, .. } = *s.ast.kind(b)
        {
            self.eval(s, lhs);
            self.eval(s, rhs);
            self.abe.if_(kind);
        } else {
            self.eval(s, expr);
            self.abe.if_(kind);
        }
    }

    /// `LoopEnd(cx, expr)`: branch back to the loop start when the condition holds.
    fn loop_end_cond(&mut self, s: &mut Sema, expr: Option<NodeId>) {
        let Some(expr) = expr else {
            self.abe.push_boolean(true);
            self.abe.loop_end(IF_true);
            return;
        };
        let ben = self.condition_binary(s, expr);
        let mut kind = IF_true;
        if let Some(b) = ben {
            kind = match self.binary_method_id(s, b) {
                BINARY_LessThanOp => IF_lt,
                BINARY_GreaterThanOp => IF_gt,
                BINARY_LessThanOrEqualOp => IF_le,
                BINARY_GreaterThanOrEqualOp => IF_ge,
                BINARY_EqualsOp_II | BINARY_EqualsOp => IF_eq,
                BINARY_NotEqualsOp_II | BINARY_NotEqualsOp => IF_ne,
                BINARY_StrictEqualsOp_II | BINARY_StrictEqualsOp => IF_stricteq,
                BINARY_StrictNotEqualsOp_II | BINARY_StrictNotEqualsOp => IF_strictne,
                _ => IF_true,
            };
        }
        if kind != IF_true
            && let Some(b) = ben
            && let Kind::Binary { lhs, rhs, .. } = *s.ast.kind(b)
        {
            self.eval(s, lhs);
            self.eval(s, rhs);
            self.abe.loop_end(kind);
        } else {
            self.eval(s, expr);
            self.abe.loop_end(IF_true);
        }
    }

    /// `node.inTerminalBlock()`: the node's flow block has no successors.
    pub(super) fn in_terminal_block(&self, n: NodeId) -> bool {
        match self.fa.fnd.get(&n).and_then(|d| d.block) {
            Some(b) => self.fa.g.block(b).succs.is_empty(),
            None => false,
        }
    }

    fn loop_index(&self, n: NodeId) -> i32 {
        self.fa.fnd.get(&n).map(|d| d.loop_index).unwrap_or(-1)
    }

    pub(super) fn if_statement(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::If { cond, then, els } = *s.ast.kind(n) else { return };
        let (is_true, is_false) = self.fa.fnd.get(&n).map(|d| (d.is_true, d.is_false)).unwrap_or((false, false));
        if is_true {
            if let Some(t) = then {
                self.eval(s, t);
            }
        } else if is_false {
            if let Some(e) = els {
                self.eval(s, e);
            }
        } else {
            self.if_cond(s, cond);
            if let Some(t) = then {
                self.eval(s, t);
            }
            if let Some(e) = els {
                let then_falls = then.map(|t| !self.in_terminal_block(t)).unwrap_or(true);
                if then_falls {
                    self.abe.else_();
                }
                let ip = self.abe.ip();
                self.abe.patch_if(ip);
                self.eval(s, e);
                if then_falls {
                    let ip = self.abe.ip();
                    self.abe.patch_else(ip);
                }
            } else {
                let ip = self.abe.ip();
                self.abe.patch_if(ip);
            }
        }
    }

    pub(super) fn conditional(&mut self, s: &mut Sema, cond: NodeId, then: NodeId, els: NodeId) {
        self.if_cond(s, cond);
        self.eval(s, then);
        let falls = !self.in_terminal_block(then);
        if falls {
            self.abe.else_();
        }
        let ip = self.abe.ip();
        self.abe.patch_if(ip);
        self.eval(s, els);
        if falls {
            let ip = self.abe.ip();
            self.abe.patch_else(ip);
        }
    }

    pub(super) fn switch_statement(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::Switch { expr, statements } = *s.ast.kind(n) else { return };
        let loop_index = self.loop_index(n);
        let reg_offset = self.reg_offset(s);
        self.case_exprs.push(Vec::new());
        self.abe.switch_begin(&s.cx);
        if let Some(st) = statements {
            self.eval(s, st);
        }
        {
            let ce = self.case_exprs.last().cloned().unwrap_or_default();
            let has_default = ce.iter().any(|e| e.is_none());
            if !has_default {
                if let Some(c) = self.case_exprs.last_mut() {
                    c.push(None);
                }
                self.abe.case_label(true);
            }
        }
        self.abe.break_(&s.cx, loop_index);
        let ip = self.abe.ip();
        self.abe.patch_switch_begin(ip);
        self.eval(s, expr);
        let temp_reg = self.abe.allocate_temp();
        self.abe.store_register(reg_offset + temp_reg);
        let mut case_index = 0usize;
        let mut default_index = 0;
        let mut patch_else = Vec::new();
        let ce = self.case_exprs.last().cloned().unwrap_or_default();
        if !ce.is_empty() {
            case_index = 0;
            while case_index < ce.len() {
                match ce[case_index] {
                    Some(e) => {
                        self.eval(s, e);
                        self.abe.load_register(reg_offset + temp_reg);
                        self.abe.if_(IF_strictne);
                    }
                    None => {
                        self.abe.push_boolean(false);
                        self.abe.if_(IF_false);
                        default_index = case_index as i32;
                    }
                }
                self.abe.push_case_index(case_index as i32);
                let falls = match ce[case_index] {
                    None => true,
                    Some(e) => !self.in_terminal_block(e),
                };
                if falls {
                    self.abe.else_();
                }
                patch_else.push(falls);
                let ip = self.abe.ip();
                self.abe.patch_if(ip);
                case_index += 1;
            }
        }
        self.abe.push_case_index(default_index);
        while case_index > 0 {
            case_index -= 1;
            if patch_else.last() == Some(&true) {
                let ip = self.abe.ip();
                self.abe.patch_else(ip);
            }
            patch_else.pop();
        }
        self.case_exprs.pop();
        self.abe.free_temp(temp_reg);
        self.abe.switch_table();
        self.abe.patch_break(loop_index);
    }

    pub(super) fn case_label(&mut self, _s: &mut Sema, label: Option<NodeId>) {
        if let Some(c) = self.case_exprs.last_mut() {
            c.push(label);
        }
        self.abe.case_label(label.is_none());
    }

    pub(super) fn do_statement(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::Do { stmt, expr } = *s.ast.kind(n) else { return };
        let li = self.loop_index(n);
        self.abe.loop_begin(&s.cx);
        let ip = self.abe.ip();
        self.abe.patch_loop_begin(ip);
        if let Some(st) = stmt {
            self.eval(s, st);
        }
        self.abe.patch_continue(li);
        self.loop_end_cond(s, Some(expr));
        self.abe.patch_break(li);
    }

    pub(super) fn while_statement(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::While { expr, stmt } = *s.ast.kind(n) else { return };
        let li = self.loop_index(n);
        self.abe.loop_begin(&s.cx);
        if let Some(st) = stmt {
            self.eval(s, st);
        }
        let ip = self.abe.ip();
        self.abe.patch_loop_begin(ip);
        self.abe.patch_continue(li);
        self.loop_end_cond(s, Some(expr));
        self.abe.patch_break(li);
    }

    pub(super) fn for_statement(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::For { init, test, incr, stmt, .. } = *s.ast.kind(n) else { return };
        let li = self.loop_index(n);
        let temp_count = self.abe.get_temp_count();
        if let Some(i) = init {
            self.eval(s, i);
        }
        self.abe.loop_begin(&s.cx);
        if let Some(st) = stmt {
            self.eval(s, st);
        }
        self.abe.patch_continue(li);
        if let Some(x) = incr {
            self.eval(s, x);
        }
        let ip = self.abe.ip();
        self.abe.patch_loop_begin(ip);
        self.loop_end_cond(s, test);
        self.abe.patch_break(li);
        let mut i = self.abe.get_temp_count();
        while i > temp_count {
            self.abe.free_temp(i - 2);
            i -= 1;
        }
    }

    pub(super) fn with_statement(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::With { expr, stmt } = *s.ast.kind(n) else { return };
        self.eval(s, expr);
        let reg_offset = self.reg_offset(s);
        let with_object_reg = self.abe.allocate_temp();
        self.abe.dup();
        self.abe.store_register(reg_offset + with_object_reg);
        let Some(act) = self.fa.fnd.get(&n).and_then(|d| d.activation) else { return self.fail(s) };
        if let Some(b) = s.cx.o(act).builder {
            s.cx.bm(b).temp_reg = with_object_reg;
        }
        s.cx.push_scope(act);
        self.abe.push_with();
        if let Some(st) = stmt {
            let saved = self.in_with;
            self.in_with = true;
            let save_depth = s.cx.with_depth;
            s.cx.with_depth = s.cx.scopes.len() as i32 - 1;
            self.eval(s, st);
            self.in_with = saved;
            s.cx.with_depth = save_depth;
        }
        self.abe.pop_scope();
        s.cx.pop_scope();
        self.abe.free_temp(with_object_reg);
    }

    /// Pop a catch scope before calling finally blocks.
    fn leave_catch_scope(&mut self, s: &Sema) {
        if let Some(b) = s.cx.o(s.cx.scope()).builder
            && s.cx.b(b).is_catch()
        {
            let t = s.cx.b(b).temp_reg;
            self.abe.pop_scope();
            self.abe.kill_temp(t);
        }
    }

    pub(super) fn return_statement(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::Return { expr, .. } = *s.ast.kind(n) else { return };
        if let Some(e) = expr {
            self.eval(s, e);
        }
        if self.exception_state.map(|e| e.any_finally_present).unwrap_or(false) {
            self.leave_catch_scope(s);
            let mut reg_offset = -1;
            let mut temp_index_reg = -1;
            if expr.is_some() {
                reg_offset = self.reg_offset(s);
                temp_index_reg = self.abe.allocate_temp();
                let nt = s.cx.no_type();
                let Some(q) = s.cx.td(nt).qname.clone() else { return self.fail(s) };
                self.abe.check_type(&mut s.cx, &q);
                self.abe.store_register(reg_offset + temp_index_reg);
            }
            self.abe.call_finally(-1);
            if expr.is_some() {
                self.abe.load_register(reg_offset + temp_index_reg);
                self.abe.free_temp(temp_index_reg);
            }
        }
        self.abe.return_(if expr.is_some() { TYPE_none } else { TYPE_void });
    }

    pub(super) fn throw_statement(&mut self, s: &mut Sema, expr: Option<NodeId>) {
        if let Some(e) = expr {
            self.eval(s, e);
        }
        if let Some(es) = self.exception_state
            && es.finally_present
            && !es.ignore_throws
        {
            self.leave_catch_scope(s);
            let reg_offset = self.reg_offset(s);
            let temp_index_reg = self.abe.allocate_temp();
            let nt = s.cx.no_type();
            let Some(q) = s.cx.td(nt).qname.clone() else { return self.fail(s) };
            self.abe.check_type(&mut s.cx, &q);
            self.abe.store_register(reg_offset + temp_index_reg);
            self.abe.call_finally(1);
            self.abe.load_register(reg_offset + temp_index_reg);
            self.abe.free_temp(temp_index_reg);
        }
        self.abe.throw();
    }

    pub(super) fn try_statement(&mut self, s: &mut Sema, n: NodeId) {
        use crate::sema::numbers::NumberConstant;
        let Kind::Try { tryblock, catchlist, finallyblock } = *s.ast.kind(n) else { return };
        let inside_finally = self.exception_state.map(|e| e.inside_finally).unwrap_or(false);
        let saved = self.exception_state;
        let mut es = ExceptionState::default();
        if let Some(sv) = saved {
            es.any_finally_present = sv.any_finally_present;
        }
        self.exception_state = Some(es);
        if finallyblock.is_some() {
            if let Some(e) = self.exception_state.as_mut() {
                e.any_finally_present = true;
            }
            self.abe.try_(&s.cx, true);
        }
        self.abe.try_(&s.cx, false);
        let reg_offset = self.reg_offset(s);
        let mut temp_index_reg = -2;
        if let Some(e) = self.exception_state.as_mut() {
            e.ignore_throws = true;
        }
        if inside_finally {
            temp_index_reg = self.abe.allocate_temp();
            let nt = s.cx.no_type();
            let Some(q) = s.cx.td(nt).qname.clone() else { return self.fail(s) };
            self.abe.check_type(&mut s.cx, &q);
            self.abe.store_register(reg_offset + temp_index_reg);
        }
        self.eval(s, tryblock);
        self.abe.catch_clauses_begin();
        if let Some(c) = catchlist {
            self.eval(s, c);
        }
        self.abe.catch_clauses_end();
        if let Some(e) = self.exception_state.as_mut() {
            e.ignore_throws = false;
        }
        self.abe.finally_clause_begin();
        self.abe.finally_clause_end();
        if let Some(f) = finallyblock {
            let Kind::FinallyClause { default_catch, .. } = *s.ast.kind(f) else { return };
            self.abe.push_number(NumberConstant::Int(-1), TYPE_int);
            self.abe.catch_clauses_begin();
            if let Some(e) = self.exception_state.as_mut() {
                e.finally_present = true;
            }
            self.eval(s, default_catch);
            self.abe.catch_clauses_end();
            self.abe.finally_clause_begin();
            if let Some(e) = self.exception_state.as_mut() {
                e.finally_present = false;
                e.inside_finally = true;
            }
            self.eval(s, f);
            self.abe.finally_clause_end();
        }
        if temp_index_reg > -2 {
            self.abe.load_register(reg_offset + temp_index_reg);
            let it = s.cx.int_type();
            let Some(q) = s.cx.td(it).qname.clone() else { return self.fail(s) };
            self.abe.check_type(&mut s.cx, &q);
            self.abe.free_temp(temp_index_reg);
        }
        self.exception_state = saved;
    }

    pub(super) fn catch_clause(&mut self, s: &mut Sema, n: NodeId) {
        use crate::sema::numbers::NumberConstant;
        let Kind::CatchClause { parameter, statements } = *s.ast.kind(n) else { return };
        let reg_offset = self.reg_offset(s);
        let Some(act) = self.fa.fnd.get(&n).and_then(|d| d.activation) else { return self.fail(s) };
        let Some(bui) = s.cx.o(act).builder else { return self.fail(s) };
        let var_offset = s.cx.b(bui).var_offset;
        s.cx.push_scope(act);
        let mut slot = None;
        let ty;
        let mut qname = None;
        match parameter.filter(|&p| matches!(s.ast.kind(p), Kind::Parameter { .. })) {
            Some(p) => {
                let Some(r) = s.nodes.r(p) else { return self.fail(s) };
                slot = s.cx.ref_slot_kind(r, K_GET);
                let Some(sl) = slot else { return self.fail(s) };
                let Some(t) = s.cx.s(sl).ty else { return self.fail(s) };
                ty = t;
                let pns = s.cx.public_namespace();
                qname = Some(QName { ns: Some(pns), name: s.cx.r(r).name, params: None });
            }
            None => {
                let nt = s.cx.no_type();
                ty = s.cx.default_type_info(nt);
            }
        }
        let tv = s.cx.ti(ty).ty;
        let class_name = tv.and_then(|t| s.cx.o(t).builder).and_then(|b| s.cx.b(b).classname.clone());
        self.abe.catch_(&mut s.cx, class_name.as_ref(), qname.as_ref());
        if self.frame.with_this {
            self.abe.load_this();
            self.abe.push_scope();
        }
        let n_scopes = s.cx.scopes.len() as i32;
        let mut i = self.frame.first_inner_scope;
        while i < n_scopes {
            if let Some(b) = s.cx.scope_at(i).and_then(|o| s.cx.o(o).builder) {
                let temp_reg = s.cx.b(b).temp_reg;
                if temp_reg != -1 {
                    self.abe.load_register(temp_reg + reg_offset);
                    if s.cx.b(b).is_with() {
                        self.abe.push_with();
                    } else {
                        self.abe.push_scope();
                    }
                }
            }
            i += 1;
        }
        let ci = self.frame.catch_index;
        self.abe.new_catch(ci);
        self.abe.dup();
        let temp_activation_reg = self.abe.allocate_temp();
        s.cx.bm(bui).temp_reg = temp_activation_reg;
        self.abe.store_register(reg_offset + temp_activation_reg);
        if qname.is_some() {
            self.abe.dup();
        }
        self.abe.push_scope();
        if qname.is_some() {
            self.abe.swap();
            let vi = slot.map(|x| s.cx.s(x).var_index()).unwrap_or(0);
            self.abe.store_var(vi + var_offset);
        }
        self.frame.catch_index += 1;
        if let Some(st) = statements {
            self.eval(s, st);
        }
        if self.exception_state.map(|e| e.finally_present).unwrap_or(false) {
            self.abe.push_number(NumberConstant::Int(-1), TYPE_int);
        }
        self.abe.pop_scope();
        self.abe.free_temp(temp_activation_reg);
        s.cx.pop_scope();
    }

    pub(super) fn finally_clause(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::FinallyClause { statements, .. } = *s.ast.kind(n) else { return };
        self.eval(s, statements);
    }
}
