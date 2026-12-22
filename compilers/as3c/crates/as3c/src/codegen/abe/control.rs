//! ActionBlockEmitter: branches, loops, switch, labels, break/continue, exceptions.

use super::*;
use crate::codegen::rtconst::*;

impl Abe {
    /// Write a 24-bit branch offset at `at`.
    fn patch(&mut self, at: i32, offset: i32) {
        let at = at as usize;
        if at + 2 < self.code.len() {
            self.code[at] = offset as u8;
            self.code[at + 1] = (offset >> 8) as u8;
            self.code[at + 2] = (offset >> 16) as u8;
        }
    }

    /// Kill the temp registers of the scopes popped by a break/continue.
    fn pop_scopes_to(&mut self, cx: &Cx, cur_scope_index: &mut i32, target: i32, reg_offset: i32) {
        while *cur_scope_index > target {
            self.w_popscope();
            let temp_reg = cx.scope_at(*cur_scope_index).and_then(|o| cx.o(o).builder).map(|b| cx.b(b).temp_reg).unwrap_or(-1);
            if temp_reg != -1 {
                self.w_kill(temp_reg + reg_offset);
            }
            *cur_scope_index -= 1;
        }
    }

    /// The finally calls a break or continue makes on its way out of try blocks.
    fn exit_try_blocks(&mut self, cx: &Cx, loop_index: i32, cur_scope_index: &mut i32, reg_offset: i32) {
        let mut i = self.exception_blocks.len();
        while i > 0 && self.exception_blocks[i - 1].loop_index >= loop_index {
            let scope_index = self.exception_blocks[i - 1].scope_index;
            self.pop_scopes_to(cx, cur_scope_index, scope_index, reg_offset);
            if self.exception_blocks[i - 1].has_finally {
                self.w_label();
                let finally_index = self.exception_blocks[i - 1].finally_addrs.len() as i32;
                self.w_pushbyte(finally_index);
                self.w_jump();
                let ip = self.ip();
                self.exception_blocks[i - 1].fixups.push(ip - 3);
                self.w_label();
                self.pop();
                let ip = self.ip();
                self.exception_blocks[i - 1].finally_addrs.push(ip);
                self.w_label();
            }
            i -= 1;
        }
    }

    /// `Break(loop_index)`.
    pub fn break_(&mut self, cx: &Cx, loop_index: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        // `IntList.get` throws on a bad index.
        let (Some(&break_temp_count), Some(&break_scope_depth)) =
            (self.break_temp_count.get(loop_index as usize), self.break_scope_depth.get(loop_index as usize))
        else {
            self.failed = true;
            return;
        };
        if loop_index < 0 {
            self.failed = true;
            return;
        }
        let mut i = self.cur_locals - 1;
        while i >= break_temp_count {
            self.w_kill(i);
            i -= 1;
        }
        let break_scope_index = break_scope_depth - 1;
        let reg_offset = self.register_offset(cx);
        let mut cur_scope_index = cx.scope_depth() - 1;
        self.exit_try_blocks(cx, loop_index, &mut cur_scope_index, reg_offset);
        self.pop_scopes_to(cx, &mut cur_scope_index, break_scope_index, reg_offset);
        if (loop_index as usize) < self.break_addrs.len() {
            self.w_jump();
            let ip = self.ip();
            self.break_addrs[loop_index as usize].push(ip - 3);
        }
    }

    /// `Continue(loop_index)`.
    pub fn continue_(&mut self, cx: &Cx, loop_index: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        let Some(&continue_scope_depth) = self.continue_scope_depth.get(loop_index as usize).filter(|_| loop_index >= 0) else {
            self.failed = true;
            return;
        };
        let continue_scope_index = continue_scope_depth - 1;
        let reg_offset = self.register_offset(cx);
        let mut cur_scope_index = cx.scope_depth() - 1;
        self.exit_try_blocks(cx, loop_index, &mut cur_scope_index, reg_offset);
        self.pop_scopes_to(cx, &mut cur_scope_index, continue_scope_index, reg_offset);
        if loop_index >= 0 && (loop_index as usize) < self.continue_addrs.len() {
            self.w_jump();
            let ip = self.ip();
            self.continue_addrs[loop_index as usize].push(ip - 3);
        }
    }

    /// `CaseLabel(is_default)`.
    pub fn case_label(&mut self, is_default: bool) {
        self.restore_stack_depth();
        self.save_stack_depth();
        let mut need_label = true;
        let ip = self.ip();
        if is_default {
            if self.seen_default_case.last() == Some(&0) {
                self.default_addrs.push(ip);
                if let Some(c) = self.case_addrs.last_mut() {
                    c.push(ip);
                }
                if let Some(s) = self.seen_default_case.last_mut() {
                    *s = 1;
                }
            }
        } else {
            if let Some(c) = self.case_addrs.last()
                && c.last() == Some(&(ip - 1))
            {
                need_label = false;
            }
            if let Some(c) = self.case_addrs.last_mut() {
                c.push(if need_label { ip } else { ip - 1 });
            }
        }
        if need_label {
            self.w_label();
        }
        self.last_in = IKIND_OTHER;
    }

    /// `Else()`.
    pub fn else_(&mut self) {
        self.flush_debug_info();
        self.w_jump();
        let ip = self.ip();
        self.else_addrs.push(ip - 3);
        self.last_in = IKIND_OTHER;
    }

    fn branch(&mut self, kind: i32, offset: i32) {
        match kind {
            IF_false => self.w_iffalse_off(offset),
            IF_true => self.w_iftrue_off(offset),
            IF_lt => self.w_iflt_off(offset),
            IF_le => self.w_ifle_off(offset),
            IF_gt => self.w_ifgt_off(offset),
            IF_ge => self.w_ifge_off(offset),
            IF_eq => self.w_ifeq_off(offset),
            IF_ne => self.w_ifne_off(offset),
            IF_stricteq => self.w_ifstricteq_off(offset),
            IF_strictne => self.w_ifstrictne_off(offset),
            IF_nlt => self.w_ifnlt_off(offset),
            IF_nle => self.w_ifnle_off(offset),
            IF_ngt => self.w_ifngt_off(offset),
            IF_nge => self.w_ifnge_off(offset),
            _ => {}
        }
    }

    /// `If(kind)`.
    pub fn if_(&mut self, kind: i32) {
        self.flush_debug_info();
        self.branch(kind, 0);
        let ip = self.ip();
        self.if_addrs.push(ip - 3);
        self.save_stack_depth();
        self.last_in = IKIND_OTHER;
    }

    /// `LabelStatementBegin()`.
    pub fn label_statement_begin(&mut self, cx: &Cx) {
        self.break_addrs.push(Vec::new());
        self.break_scope_depth.push(cx.scope_depth());
        self.break_temp_count.push(self.cur_locals);
        self.continue_addrs.push(Vec::new());
        self.continue_scope_depth.push(cx.scope_depth());
    }

    /// `LabelStatementEnd(loop_index)`.
    pub fn label_statement_end(&mut self, loop_index: i32) {
        self.patch_break(loop_index);
        self.patch_continue(loop_index);
    }

    /// `LoopBegin()`.
    pub fn loop_begin(&mut self, cx: &Cx) {
        self.label_statement_begin(cx);
        self.w_jump();
        let ip = self.ip();
        self.loopbegin_addrs.push(ip - 3);
        self.w_label();
        self.last_in = IKIND_OTHER;
    }

    /// `LoopEnd(kind)`.
    pub fn loop_end(&mut self, kind: i32) {
        self.flush_debug_info();
        let addr = self.ip();
        let offset = self.loopbegin_addrs.last().copied().unwrap_or(0) - addr + 2 - 3;
        self.branch(kind, offset);
        self.loopbegin_addrs.pop();
        self.last_in = IKIND_OTHER;
    }

    /// `PatchBreak(loop_index)`.
    pub fn patch_break(&mut self, _loop_index: i32) {
        self.flush_debug_info();
        let target = self.ip();
        let mut addrs = self.break_addrs.pop().unwrap_or_default();
        while let Some(i) = addrs.pop() {
            self.patch(i, target - i + 1 - 4);
        }
        self.break_scope_depth.pop();
        self.break_temp_count.pop();
        self.last_in = IKIND_OTHER;
    }

    /// `PatchContinue(loop_index)`.
    pub fn patch_continue(&mut self, _loop_index: i32) {
        self.flush_debug_info();
        let target = self.ip();
        let mut addrs = self.continue_addrs.pop().unwrap_or_default();
        while let Some(i) = addrs.pop() {
            self.patch(i, target - i + 1 - 4);
        }
        self.continue_scope_depth.pop();
        self.last_in = IKIND_OTHER;
    }

    /// `PatchElse(target)`.
    pub fn patch_else(&mut self, target: i32) {
        self.flush_debug_info();
        let i = self.else_addrs.pop().unwrap_or(0);
        self.patch(i, target - i + 1 - 4);
        self.last_in = IKIND_OTHER;
    }

    /// `PatchIf(target)`.
    pub fn patch_if(&mut self, target: i32) {
        self.flush_debug_info();
        self.restore_stack_depth();
        let i = self.if_addrs.pop().unwrap_or(0);
        self.patch(i, target - i + 1 - 4);
        self.last_in = IKIND_OTHER;
    }

    /// `PatchLoopBegin(target)`.
    pub fn patch_loop_begin(&mut self, target: i32) {
        self.flush_debug_info();
        let i = self.loopbegin_addrs.last().copied().unwrap_or(0);
        self.patch(i, target - i + 1 - 4);
        self.last_in = IKIND_OTHER;
    }

    /// `PatchSwitchBegin(addr)`.
    pub fn patch_switch_begin(&mut self, addr: i32) {
        self.flush_debug_info();
        self.restore_stack_depth();
        let i = self.switchbegin_addrs.pop().unwrap_or(0);
        self.patch(i, addr - i + 1 - 4);
        self.last_in = IKIND_OTHER;
        self.seen_default_case.pop();
    }

    /// `SwitchBegin()`.
    pub fn switch_begin(&mut self, cx: &Cx) {
        self.seen_default_case.push(0);
        self.case_addrs.push(Vec::new());
        self.label_statement_begin(cx);
        self.w_jump();
        let ip = self.ip();
        self.switchbegin_addrs.push(ip - 3);
        self.save_stack_depth();
        self.last_in = IKIND_OTHER;
    }

    /// `SwitchTable()`.
    pub fn switch_table(&mut self) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        let start = self.ip();
        self.w_lookupswitch();
        let default_addr = self.default_addrs.pop().unwrap_or(0);
        factory::int24(&mut self.code, default_addr - start);
        let case_addr = self.case_addrs.pop().unwrap_or_default();
        factory::int(&mut self.code, case_addr.len() as i64 - 1);
        for a in &case_addr {
            factory::int24(&mut self.code, a - start);
        }
        let switch_continues = self.continue_addrs.pop().unwrap_or_default();
        if let Some(outer) = self.continue_addrs.last_mut() {
            outer.extend(switch_continues);
        }
        self.continue_scope_depth.pop();
    }

    // ---------------------------------------------------------------- exceptions

    /// `Try(hasFinally)`.
    pub fn try_(&mut self, cx: &Cx, has_finally: bool) {
        let eb = ExceptionBlock {
            try_start: self.ip(),
            has_finally,
            scope_index: cx.scope_depth() - 1,
            loop_index: self.break_addrs.len() as i32 - 1,
            ..Default::default()
        };
        self.exception_blocks.push(eb);
        self.last_in = IKIND_OTHER;
        self.flush_debug_info();
    }

    /// `CatchClausesBegin()`.
    pub fn catch_clauses_begin(&mut self) {
        let ip = self.ip();
        let cl = self.cur_locals;
        if let Some(eb) = self.exception_blocks.last_mut() {
            eb.try_end = ip;
            eb.cur_locals = cl;
        }
        self.last_in = IKIND_OTHER;
        self.flush_debug_info();
    }

    /// `CatchClausesEnd()`.
    pub fn catch_clauses_end(&mut self) {
        let target = self.ip();
        let mut fixups = self.exception_blocks.last_mut().map(|e| std::mem::take(&mut e.fixups)).unwrap_or_default();
        while let Some(j) = fixups.pop() {
            self.patch(j, target - j + 1 - 4);
        }
        self.last_in = IKIND_OTHER;
        self.flush_debug_info();
    }

    /// `CallFinally(numFinallys)`.
    pub fn call_finally(&mut self, num_finallys: i32) {
        self.flush_debug_info();
        let mut invoked = 0;
        let mut i = self.exception_blocks.len();
        while i > 0 {
            if self.cur_locals > self.exception_blocks[i - 1].cur_locals {
                self.exception_blocks[i - 1].cur_locals = self.cur_locals;
            }
            if self.exception_blocks[i - 1].has_finally {
                let finally_index = self.exception_blocks[i - 1].finally_addrs.len() as i32;
                self.w_pushbyte(finally_index);
                self.w_jump();
                let ip = self.ip();
                self.exception_blocks[i - 1].fixups.push(ip - 3);
                self.w_label();
                self.pop();
                let ip = self.ip();
                self.exception_blocks[i - 1].finally_addrs.push(ip);
                self.w_label();
                invoked += 1;
                if invoked == num_finallys {
                    break;
                }
            }
            i -= 1;
        }
        self.last_in = IKIND_OTHER;
    }

    /// `FinallyClauseBegin()`.
    pub fn finally_clause_begin(&mut self) {
        let cl = self.cur_locals;
        if let Some(eb) = self.exception_blocks.last_mut() {
            let temp = eb.cur_locals;
            eb.cur_locals = cl;
            self.cur_locals = temp;
        }
    }

    /// `FinallyClauseEnd()`.
    pub fn finally_clause_end(&mut self) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        let fixups = self.exception_blocks.last().map(|e| e.finally_addrs.clone()).unwrap_or_default();
        if !fixups.is_empty() {
            let start = self.ip();
            self.w_lookupswitch();
            factory::int24(&mut self.code, 0);
            factory::int(&mut self.code, fixups.len() as i64 - 1);
            for f in &fixups {
                factory::int24(&mut self.code, f - start);
            }
            let offset = self.ip() - start;
            self.patch(start + 1, offset);
        }
        if let Some(eb) = self.exception_blocks.pop() {
            self.cur_locals = eb.cur_locals;
        }
    }

    /// `Catch(type, name)`: `type_name` is the class name of the caught type
    /// (`type.builder.classname`).
    pub fn catch_(&mut self, cx: &mut Cx, type_name: Option<&QName>, name: Option<&QName>) {
        self.flush_debug_info();
        self.w_jump();
        let ip = self.ip();
        let (try_start, try_end) = match self.exception_blocks.last_mut() {
            Some(eb) => {
                eb.fixups.push(ip - 3);
                (eb.try_start, eb.try_end)
            }
            None => (0, 0),
        };
        factory::int(&mut self.exception_table, try_start as i64);
        factory::int(&mut self.exception_table, try_end as i64);
        let ip = self.ip();
        factory::int(&mut self.exception_table, ip as i64);
        let class_index = self.add_class_name(cx, type_name);
        factory::int(&mut self.exception_table, class_index as i64);
        let name_index = match name {
            Some(n) => self.add_class_name(cx, Some(n)),
            None => 0,
        };
        factory::int(&mut self.exception_table, name_index as i64);
        self.stack(1);
        self.exception_count += 1;
        self.last_in = IKIND_OTHER;
    }

    /// `Throw()`.
    pub fn throw(&mut self) {
        self.flush_debug_info();
        self.w_throw();
        self.last_in = IKIND_OTHER;
    }
}
