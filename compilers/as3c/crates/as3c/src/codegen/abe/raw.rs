//! The raw instruction writers of ASC's ActionBlockEmitter (`Pushbyte(code, n)`, …): each
//! adjusts the stack (and scope) depth and appends one instruction to the current method's
//! code. Generated from ActionBlockEmitter.java; the irregular ones are written by hand below.

#![allow(dead_code)]

use super::Abe;
use crate::codegen::consts::*;
use crate::codegen::factory::{byte, int, int24};

impl Abe {
    pub fn w_bkpt(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_bkpt);
    }
    pub fn w_nop(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_nop);
    }
    pub fn w_throw(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_throw);
    }
    pub fn w_jump(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_jump);
        int24(&mut self.code, 0);
    }
    pub fn w_label(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_label);
    }
    pub fn w_iftrue(&mut self) {
        self.w_iftrue_off(0);
    }
    pub fn w_iftrue_off(&mut self, offset: i32) {
        self.stack(-1);
        byte(&mut self.code, OP_iftrue);
        int24(&mut self.code, offset);
    }
    pub fn w_iffalse(&mut self) {
        self.w_iffalse_off(0);
    }
    pub fn w_iffalse_off(&mut self, offset: i32) {
        self.stack(-1);
        byte(&mut self.code, OP_iffalse);
        int24(&mut self.code, offset);
    }
    pub fn w_ifeq(&mut self) {
        self.w_ifeq_off(0);
    }
    pub fn w_ifeq_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifeq);
        int24(&mut self.code, offset);
    }
    pub fn w_ifne(&mut self) {
        self.w_ifne_off(0);
    }
    pub fn w_ifne_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifne);
        int24(&mut self.code, offset);
    }
    pub fn w_iflt(&mut self) {
        self.w_iflt_off(0);
    }
    pub fn w_iflt_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_iflt);
        int24(&mut self.code, offset);
    }
    pub fn w_ifle(&mut self) {
        self.w_ifle_off(0);
    }
    pub fn w_ifle_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifle);
        int24(&mut self.code, offset);
    }
    pub fn w_ifgt(&mut self) {
        self.w_ifgt_off(0);
    }
    pub fn w_ifgt_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifgt);
        int24(&mut self.code, offset);
    }
    pub fn w_ifge(&mut self) {
        self.w_ifge_off(0);
    }
    pub fn w_ifge_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifge);
        int24(&mut self.code, offset);
    }
    pub fn w_ifstricteq(&mut self) {
        self.w_ifstricteq_off(0);
    }
    pub fn w_ifstricteq_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifstricteq);
        int24(&mut self.code, offset);
    }
    pub fn w_ifstrictne(&mut self) {
        self.w_ifstrictne_off(0);
    }
    pub fn w_ifstrictne_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifstrictne);
        int24(&mut self.code, offset);
    }
    pub fn w_ifnlt(&mut self) {
        self.w_ifnlt_off(0);
    }
    pub fn w_ifnlt_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifnlt);
        int24(&mut self.code, offset);
    }
    pub fn w_ifnle(&mut self) {
        self.w_ifnle_off(0);
    }
    pub fn w_ifnle_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifnle);
        int24(&mut self.code, offset);
    }
    pub fn w_ifngt(&mut self) {
        self.w_ifngt_off(0);
    }
    pub fn w_ifngt_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifngt);
        int24(&mut self.code, offset);
    }
    pub fn w_ifnge(&mut self) {
        self.w_ifnge_off(0);
    }
    pub fn w_ifnge_off(&mut self, offset: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_ifnge);
        int24(&mut self.code, offset);
    }
    pub fn w_lookupswitch(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_lookupswitch);
    }
    pub fn w_pushnull(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_pushnull);
    }
    pub fn w_pushundefined(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_pushundefined);
    }
    pub fn w_pushuninitialized(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_pushuninitialized);
    }
    pub fn w_pushstring(&mut self, id: i32) {
        self.stack(1);
        byte(&mut self.code, OP_pushstring);
        int(&mut self.code, (id) as i64);
    }
    pub fn w_pushnamespace(&mut self, id: i32) {
        self.stack(1);
        byte(&mut self.code, OP_pushnamespace);
        int(&mut self.code, (id) as i64);
    }
    pub fn w_pushuint(&mut self, id: i32) {
        self.stack(1);
        byte(&mut self.code, OP_pushuint);
        int(&mut self.code, (id) as i64);
    }
    pub fn w_pushdouble(&mut self, id: i32) {
        self.stack(1);
        byte(&mut self.code, OP_pushdouble);
        int(&mut self.code, (id) as i64);
    }
    pub fn w_pushdecimal(&mut self, id: i32) {
        self.stack(1);
        byte(&mut self.code, OP_pushdecimal);
        int(&mut self.code, (id) as i64);
    }
    pub fn w_pushint(&mut self, id: i32) {
        self.stack(1);
        byte(&mut self.code, OP_pushint);
        int(&mut self.code, (id) as i64);
    }
    pub fn w_pushbyte(&mut self, n: i32) {
        self.stack(1);
        byte(&mut self.code, OP_pushbyte);
        byte(&mut self.code, n);
    }
    pub fn w_pushshort(&mut self, n: i32) {
        self.stack(1);
        byte(&mut self.code, OP_pushshort);
        int(&mut self.code, (n) as i64);
    }
    pub fn w_pushtrue(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_pushtrue);
    }
    pub fn w_pushfalse(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_pushfalse);
    }
    pub fn w_pushnan(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_pushnan);
    }
    pub fn w_pop(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_pop);
    }
    pub fn w_dup(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_dup);
    }
    pub fn w_swap(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_swap);
    }
    pub fn w_newfunction(&mut self, id: i32) {
        self.stack(1);
        byte(&mut self.code, OP_newfunction);
        int(&mut self.code, (id) as i64);
    }
    pub fn w_newclass(&mut self, class_info: i32) {
        self.stack(0);
        byte(&mut self.code, OP_newclass);
        int(&mut self.code, (class_info) as i64);
    }
    pub fn w_callstatic(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1);
        byte(&mut self.code, OP_callstatic);
        int(&mut self.code, (index) as i64);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_callmethod(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1);
        byte(&mut self.code, OP_callmethod);
        int(&mut self.code, (index) as i64);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_callsuper(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1);
        byte(&mut self.code, OP_callsuper);
        int(&mut self.code, (index) as i64);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_constructsuper(&mut self, size: i32) {
        self.stack(0 - size - 1);
        byte(&mut self.code, OP_constructsuper);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_callproperty(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1);
        byte(&mut self.code, OP_callproperty);
        int(&mut self.code, (index) as i64);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_callproplex(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1);
        byte(&mut self.code, OP_callproplex);
        int(&mut self.code, (index) as i64);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_constructproperty(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1);
        byte(&mut self.code, OP_constructprop);
        int(&mut self.code, (index) as i64);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_returnvoid(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_returnvoid);
    }
    pub fn w_returnvalue(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_returnvalue);
    }
    pub fn w_newactivation(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_newactivation);
    }
    pub fn w_newcatch(&mut self, index: i32) {
        self.stack(1);
        byte(&mut self.code, OP_newcatch);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_newobject(&mut self, size: i32) {
        self.stack(1 - size * 2);
        byte(&mut self.code, OP_newobject);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_newarray(&mut self, size: i32) {
        self.stack(1 - size);
        byte(&mut self.code, OP_newarray);
        int(&mut self.code, (size) as i64);
    }
    pub fn w_getglobalscope(&mut self) {
        self.stack(1);
        byte(&mut self.code, OP_getglobalscope);
    }
    pub fn w_getscopeobject(&mut self, index: i32) {
        self.stack(1);
        byte(&mut self.code, OP_getscopeobject);
        byte(&mut self.code, index);
    }
    pub fn w_getproperty(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_getproperty);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_getsuper(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_getsuper);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_descendants(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_getdescendants);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_deletedescendants(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_deldescendants);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_delproperty(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_deleteproperty);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_setproperty(&mut self, index: i32) {
        byte(&mut self.code, OP_setproperty);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_initproperty(&mut self, index: i32) {
        byte(&mut self.code, OP_initproperty);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_setsuper(&mut self, property: i32) {
        byte(&mut self.code, OP_setsuper);
        int(&mut self.code, (property) as i64);
    }
    pub fn w_pushwith(&mut self) {
        self.stack(-1);
        self.scope(1);
        byte(&mut self.code, OP_pushwith);
    }
    pub fn w_pushscope(&mut self) {
        self.stack(-1);
        self.scope(1);
        byte(&mut self.code, OP_pushscope);
    }
    pub fn w_popscope(&mut self) {
        self.stack(0);
        self.scope(-1);
        byte(&mut self.code, OP_popscope);
    }
    pub fn w_nextname(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_nextname);
    }
    pub fn w_nextvalue(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_nextvalue);
    }
    /// `Descendants(code)` (no operand).
    pub fn w_descendants0(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_getdescendants);
    }
    pub fn w_hasnext(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_hasnext);
    }
    pub fn w_hasnext2(&mut self, object_register: i32, index_register: i32) {
        self.stack(1);
        byte(&mut self.code, OP_hasnext2);
        int(&mut self.code, (object_register) as i64);
        int(&mut self.code, (index_register) as i64);
    }
    pub fn w_convert_s(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_convert_s);
    }
    pub fn w_esc_xelem(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_esc_xelem);
    }
    pub fn w_esc_xattr(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_esc_xattr);
    }
    pub fn w_check_filter(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_checkfilter);
    }
    pub fn w_convert_i(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_convert_i);
    }
    pub fn w_convert_u(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_convert_u);
    }
    pub fn w_convert_d(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_convert_d);
    }
    pub fn w_convert_m(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_convert_m);
    }
    pub fn w_convert_m_p(&mut self, decimal_params: i32) {
        self.stack(0);
        byte(&mut self.code, OP_convert_m_p);
        int(&mut self.code, (decimal_params) as i64);
    }
    pub fn w_convert_b(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_convert_b);
    }
    pub fn w_convert_o(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_convert_o);
    }
    pub fn w_coerce(&mut self, name: i32) {
        self.stack(0);
        byte(&mut self.code, OP_coerce);
        int(&mut self.code, (name) as i64);
    }
    pub fn w_coerce_a(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_coerce_a);
    }
    pub fn w_coerce_s(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_coerce_s);
    }
    pub fn w_astype(&mut self, name: i32) {
        self.stack(0);
        byte(&mut self.code, OP_astype);
        int(&mut self.code, (name) as i64);
    }
    pub fn w_astypelate(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_astypelate);
    }
    pub fn w_negate(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_negate);
    }
    pub fn w_negate_i(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_negate_i);
    }
    pub fn w_negate_p(&mut self, param: i32) {
        self.stack(0);
        byte(&mut self.code, OP_negate_p);
        int(&mut self.code, (param) as i64);
    }
    pub fn w_increment(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_increment);
    }
    pub fn w_increment_p(&mut self, decimal_params: i32) {
        self.stack(0);
        byte(&mut self.code, OP_increment_p);
        int(&mut self.code, (decimal_params) as i64);
    }
    pub fn w_increment_i(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_increment_i);
    }
    pub fn w_inclocal(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_inclocal);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_inclocal_p(&mut self, index: i32, decimal_params: i32) {
        self.stack(0);
        byte(&mut self.code, OP_inclocal_p);
        int(&mut self.code, (decimal_params) as i64);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_inclocal_i(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_inclocal_i);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_decrement(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_decrement);
    }
    pub fn w_decrement_p(&mut self, decimal_params: i32) {
        self.stack(0);
        byte(&mut self.code, OP_decrement_p);
        int(&mut self.code, (decimal_params) as i64);
    }
    pub fn w_decrement_i(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_decrement_i);
    }
    pub fn w_declocal(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_declocal);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_declocal_p(&mut self, index: i32, decimal_params: i32) {
        self.stack(0);
        byte(&mut self.code, OP_declocal_p);
        int(&mut self.code, (decimal_params) as i64);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_declocal_i(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_declocal_i);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_typeof(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_typeof);
    }
    pub fn w_not(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_not);
    }
    pub fn w_add(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_add);
    }
    pub fn w_add_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        byte(&mut self.code, OP_add_p);
        int(&mut self.code, (decimal_params) as i64);
    }
    pub fn w_add_i(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_add_i);
    }
    pub fn w_subtract(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_subtract);
    }
    pub fn w_subtract_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        byte(&mut self.code, OP_subtract_p);
        int(&mut self.code, (decimal_params) as i64);
    }
    pub fn w_subtract_i(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_subtract_i);
    }
    pub fn w_multiply(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_multiply);
    }
    pub fn w_multiply_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        byte(&mut self.code, OP_multiply_p);
        int(&mut self.code, (decimal_params) as i64);
    }
    pub fn w_multiply_i(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_multiply_i);
    }
    pub fn w_divide(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_divide);
    }
    pub fn w_divide_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        byte(&mut self.code, OP_divide_p);
        int(&mut self.code, (decimal_params) as i64);
    }
    pub fn w_modulo(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_modulo);
    }
    pub fn w_modulo_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        byte(&mut self.code, OP_modulo_p);
        int(&mut self.code, (decimal_params) as i64);
    }
    pub fn w_lshift(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_lshift);
    }
    pub fn w_rshift(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_rshift);
    }
    pub fn w_urshift(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_urshift);
    }
    pub fn w_bitand(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_bitand);
    }
    pub fn w_bitor(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_bitor);
    }
    pub fn w_bitxor(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_bitxor);
    }
    pub fn w_equals(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_equals);
    }
    pub fn w_strictequals(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_strictequals);
    }
    pub fn w_lessthan(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_lessthan);
    }
    pub fn w_lessequals(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_lessequals);
    }
    pub fn w_greaterthan(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_greaterthan);
    }
    pub fn w_greaterequals(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_greaterequals);
    }
    pub fn w_instanceof(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_instanceof);
    }
    pub fn w_in(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_in);
    }
    pub fn w_istype(&mut self, ty: i32) {
        self.stack(0);
        byte(&mut self.code, OP_istype);
        int(&mut self.code, (ty) as i64);
    }
    pub fn w_istypelate(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_istypelate);
    }
    pub fn w_finddef(&mut self, mname: i32) {
        self.stack(1);
        byte(&mut self.code, OP_finddef);
        int(&mut self.code, (mname) as i64);
    }
    pub fn w_findpropstrict(&mut self, index: i32) {
        self.stack(1);
        byte(&mut self.code, OP_findpropstrict);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_findproperty(&mut self, index: i32) {
        self.stack(1);
        byte(&mut self.code, OP_findproperty);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_getslot(&mut self, index: i32) {
        self.stack(0);
        byte(&mut self.code, OP_getslot);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_setslot(&mut self, index: i32) {
        self.stack(-2);
        byte(&mut self.code, OP_setslot);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_bitnot(&mut self) {
        self.stack(0);
        byte(&mut self.code, OP_bitnot);
    }
    pub fn w_debug_file(&mut self, index: i32) {
        byte(&mut self.code, OP_debugfile);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_debug_line(&mut self, linenum: i32) {
        byte(&mut self.code, OP_debugline);
        int(&mut self.code, (linenum) as i64);
    }
    pub fn w_dxnslate(&mut self) {
        self.stack(-1);
        byte(&mut self.code, OP_dxnslate);
    }
    pub fn w_dxns(&mut self, index: i32) {
        self.stack(1);
        byte(&mut self.code, OP_dxns);
        int(&mut self.code, (index) as i64);
    }
    pub fn w_kill(&mut self, index: i32) {
        byte(&mut self.code, OP_kill);
        int(&mut self.code, (index) as i64);
    }

    pub fn w_callfunction(&mut self, isnew: bool, size: i32) {
        if !isnew {
            self.stack(1 - size - 2);
            byte(&mut self.code, OP_call);
        } else {
            self.stack(1 - size - 1);
            byte(&mut self.code, OP_construct);
        }
        int(&mut self.code, size as i64);
    }

    pub fn w_getlocal(&mut self, index: i32) {
        self.stack(1);
        if index <= 3 {
            byte(&mut self.code, OP_getlocal0 + index);
        } else {
            byte(&mut self.code, OP_getlocal);
            int(&mut self.code, index as i64);
        }
    }

    pub fn w_setlocal(&mut self, index: i32) {
        self.stack(-1);
        if index <= 3 {
            byte(&mut self.code, OP_setlocal0 + index);
        } else {
            byte(&mut self.code, OP_setlocal);
            int(&mut self.code, index as i64);
        }
    }

    /// `DebugLocal` (DI_LOCAL = 1).
    pub fn w_debug_local(&mut self, index: i32, slot: i32, linenum: i32) {
        byte(&mut self.code, OP_debug);
        byte(&mut self.code, 1);
        int(&mut self.code, index as i64);
        byte(&mut self.code, slot);
        int(&mut self.code, linenum as i64);
    }
}
