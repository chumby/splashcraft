//! ActionBlockEmitter: values (push, load, store, conversions), operators, calls and object
//! creation.

use super::*;
use crate::codegen::rtconst::*;
use crate::sema::numbers::NumberConstant;

impl Abe {
    fn push_begin(&mut self) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.last_in = IKIND_PUSH;
    }

    /// `Pop()` (ASC's "erase the last push" peephole is commented out).
    pub fn pop(&mut self) {
        self.flush_debug_info();
        self.w_pop();
        self.last_in = IKIND_OTHER;
    }

    /// `Dup()`.
    pub fn dup(&mut self) {
        self.push_begin();
        self.w_dup();
    }

    pub fn push_boolean(&mut self, value: bool) {
        self.push_begin();
        if value { self.w_pushtrue() } else { self.w_pushfalse() }
    }

    /// `PushEmpty()` / `PushNull()`.
    pub fn push_null(&mut self) {
        self.push_begin();
        self.w_pushnull();
    }

    pub fn push_case_index(&mut self, index: i32) {
        self.flush_debug_info();
        self.w_pushshort(index);
    }

    pub fn push_undefined(&mut self) {
        self.push_begin();
        self.w_pushundefined();
    }

    pub fn push_uninitialized(&mut self) {
        self.push_begin();
        self.w_pushuninitialized();
    }

    fn push_int_value(&mut self, ival: i32) {
        if ival as i8 as i32 == ival {
            self.w_pushbyte(ival);
        } else if ival as i16 as i32 == ival {
            self.w_pushshort(ival);
        } else {
            let index = self.ints.add(factory::constant_integer(ival));
            self.w_pushint(index);
        }
    }

    /// `PushNumber(val, type_id)`.
    pub fn push_number(&mut self, val: NumberConstant, type_id: i32) {
        self.push_begin();
        // `type_id == TYPE_uint && cx.abcVersion(TARGET_AVM1)` is always true, so the uint
        // branch below is dead.
        if type_id == TYPE_int || type_id == TYPE_uint {
            self.push_int_value(val.int_value());
        } else if type_id == TYPE_uint {
            let ival = val.uint_value();
            if (ival & 0x7F) == ival {
                self.w_pushbyte(ival as i32);
            } else if (ival & 0x7FFFF) == ival {
                self.w_pushshort(ival as i32);
            } else {
                let index = self.uints.add(factory::constant_uint(ival as i32 as i64));
                self.w_pushuint(index);
            }
        } else if type_id == TYPE_double {
            let dval = val.double_value();
            if dval.is_nan() {
                self.w_pushnan();
            } else if dval != -0.0 && !dval.is_infinite() && dval == val.int_value() as f64 {
                self.push_int_value(val.int_value());
            } else {
                let index = self.doubles.add(factory::constant_double(dval));
                self.w_pushdouble(index);
            }
        }
    }

    /// `NewNamespace(ns)`: only adds the namespace to the pool.
    pub fn new_namespace(&mut self, cx: &mut Cx, ns: ObjId) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.last_in = IKIND_OTHER;
        self.add_namespace(cx, ns);
    }

    /// `PushString(str)` (no debug info flush).
    pub fn push_string(&mut self, s: &[u16]) {
        self.last_ip = self.ip();
        self.last_in = IKIND_PUSH;
        let index = self.utf8_units(s);
        self.w_pushstring(index);
    }

    /// `PushNamespace(ns)` (no debug info flush).
    pub fn push_namespace(&mut self, cx: &mut Cx, ns: ObjId) {
        self.last_ip = self.ip();
        self.last_in = IKIND_PUSH;
        let index = self.add_namespace(cx, ns);
        self.w_pushnamespace(index);
    }

    /// `Return(type_id)`.
    pub fn return_(&mut self, type_id: i32) {
        self.flush_debug_info();
        if type_id == TYPE_void {
            self.w_returnvoid();
        } else {
            self.w_returnvalue();
        }
        self.last_in = IKIND_OTHER;
    }

    // ---------------------------------------------------------------- loads and stores

    pub fn load_global(&mut self, var_index: i32) {
        self.push_begin();
        self.w_getglobalscope();
        self.w_getslot(var_index + 1);
    }

    pub fn load_register(&mut self, reg: i32) {
        self.push_begin();
        self.w_getlocal(reg);
    }

    pub fn load_this(&mut self) {
        self.push_begin();
        self.w_getlocal(0);
    }

    pub fn load_var(&mut self, var_index: i32) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.w_getslot(var_index + 1);
        self.last_in = IKIND_OTHER;
    }

    pub fn store_global(&mut self, var_index: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_getglobalscope();
        self.w_swap();
        self.w_setslot(var_index + 1);
    }

    pub fn store_register(&mut self, reg: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_setlocal(reg);
    }

    pub fn has_next(&mut self, object_register: i32, index_register: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_hasnext2(object_register, index_register);
    }

    pub fn store_var(&mut self, var_index: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_setslot(var_index + 1);
    }

    // ---------------------------------------------------------------- conversions

    /// `CheckType(name)`: a coercion, replacing an immediately preceding one.
    pub fn check_type(&mut self, cx: &mut Cx, name: &QName) {
        let full = cx.qname_string(name);
        if full.is_empty() {
            return;
        }
        self.flush_debug_info();
        if self.last_in == IKIND_COERCE {
            self.stack(0);
            let ip = self.last_ip.max(0) as usize;
            self.code.truncate(ip);
        }
        self.last_ip = self.ip();
        self.last_in = IKIND_COERCE;
        match full.as_str() {
            "*" => self.w_coerce_a(),
            "String" => self.w_coerce_s(),
            "Boolean" => self.w_convert_b(),
            "Number" => self.w_convert_d(),
            "int" => self.w_convert_i(),
            "uint" => self.w_convert_u(),
            _ => {
                let index = self.add_class_name(cx, Some(name));
                self.w_coerce(index);
            }
        }
    }

    pub fn to_boolean(&mut self) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_convert_b();
    }

    pub fn to_native_bool(&mut self) {
        self.flush_debug_info();
    }

    /// `ToInt()` / `ToUint()` (both emit convert_i, then flush).
    pub fn to_int(&mut self) {
        self.w_convert_i();
        self.flush_debug_info();
    }

    pub fn to_double(&mut self) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_convert_d();
    }

    pub fn to_object(&mut self) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_convert_o();
    }

    pub fn to_string(&mut self) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_convert_s();
    }

    // ---------------------------------------------------------------- scopes

    pub fn push_scope(&mut self) {
        self.flush_debug_info();
        self.w_pushscope();
        self.last_ip = self.ip();
    }

    pub fn push_with(&mut self) {
        self.flush_debug_info();
        self.w_pushwith();
        self.last_ip = self.ip();
    }

    /// `PopScope()` / `PopWith()`.
    pub fn pop_scope(&mut self) {
        self.flush_debug_info();
        self.w_popscope();
        self.last_ip = self.ip();
    }

    pub fn swap(&mut self) {
        self.flush_debug_info();
        self.w_swap();
        self.last_ip = self.ip();
    }

    /// `DefaultXMLNamespace()`.
    pub fn default_xml_namespace_late(&mut self) {
        self.flush_debug_info();
        self.w_dxnslate();
        self.sets_dxns = true;
        self.last_in = IKIND_OTHER;
    }

    /// `DefaultXMLNamespace(name)`.
    pub fn default_xml_namespace(&mut self, name: &[u16]) {
        self.flush_debug_info();
        let index = self.utf8_units(name);
        self.w_dxns(index);
        self.sets_dxns = true;
        self.last_in = IKIND_OTHER;
    }

    // ---------------------------------------------------------------- objects

    pub fn new_array(&mut self, size: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_newarray(size);
    }

    pub fn new_class_object(&mut self, cx: &mut Cx, name: &QName) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.last_in = IKIND_OTHER;
        let info = self.get_class_info(cx, name);
        self.w_newclass(info);
    }

    pub fn new_function_object(&mut self, name: Sym) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        self.last_in = IKIND_OTHER;
        let mi = self.get_method_info(name);
        self.w_newfunction(mi);
    }

    pub fn new_activation(&mut self) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_newactivation();
    }

    pub fn new_catch(&mut self, index: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_newcatch(index);
    }

    pub fn new_object(&mut self, size: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_newobject(size);
    }

    // ---------------------------------------------------------------- operators and calls

    /// `InvokeBinary(op_index, numberUsage)` (decimal is off, so no `_p` forms).
    pub fn invoke_binary(&mut self, op: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        match op {
            BINARY_BinaryPlusOp_II => self.w_add_i(),
            BINARY_BinaryPlusOp => self.w_add(),
            BINARY_BinaryMinusOp_II => self.w_subtract_i(),
            BINARY_BinaryMinusOp => self.w_subtract(),
            BINARY_MultiplyOp_II => self.w_multiply_i(),
            BINARY_MultiplyOp => self.w_multiply(),
            BINARY_DivideOp => self.w_divide(),
            BINARY_ModulusOp => self.w_modulo(),
            BINARY_LeftShiftOp_II | BINARY_LeftShiftOp => self.w_lshift(),
            BINARY_RightShiftOp_II | BINARY_RightShiftOp => self.w_rshift(),
            BINARY_UnsignedRightShiftOp_II | BINARY_UnsignedRightShiftOp => self.w_urshift(),
            BINARY_LessThanOp => self.w_lessthan(),
            BINARY_GreaterThanOp => self.w_greaterthan(),
            BINARY_LessThanOrEqualOp => self.w_lessequals(),
            BINARY_GreaterThanOrEqualOp => self.w_greaterequals(),
            BINARY_EqualsOp_II | BINARY_EqualsOp => self.w_equals(),
            BINARY_StrictEqualsOp_II | BINARY_StrictEqualsOp => self.w_strictequals(),
            BINARY_NotEqualsOp_II | BINARY_NotEqualsOp => {
                self.w_equals();
                self.w_not();
            }
            BINARY_StrictNotEqualsOp_II | BINARY_StrictNotEqualsOp => {
                self.w_strictequals();
                self.w_not();
            }
            BINARY_BitwiseAndOp_II | BINARY_BitwiseAndOp => self.w_bitand(),
            BINARY_BitwiseXorOp_II | BINARY_BitwiseXorOp => self.w_bitxor(),
            BINARY_BitwiseOrOp_II | BINARY_BitwiseOrOp => self.w_bitor(),
            BINARY_InstanceofOp => self.w_instanceof(),
            BINARY_InOp => self.w_in(),
            BINARY_IsLateOp => self.w_istypelate(),
            BINARY_AsLateOp => self.w_astypelate(),
            _ => {}
        }
    }

    /// `ApplyType(size)`.
    pub fn apply_type(&mut self, size: i32) {
        self.flush_debug_info();
        self.stack(1 - size - 1);
        factory::byte(&mut self.code, OP_applytype);
        factory::int(&mut self.code, size as i64);
    }

    /// `InvokeClosure(asConstruct, size)`.
    pub fn invoke_closure(&mut self, as_construct: bool, size: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        self.w_callfunction(as_construct, size);
    }

    /// `CallProperty` / `ConstructProperty` (`callPropertyCommon`).
    #[allow(clippy::too_many_arguments)]
    pub fn call_property(
        &mut self,
        cx: &mut Cx,
        name: Sym,
        qualifiers: &[ObjId],
        size: i32,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        is_new: bool,
        is_lex: bool,
    ) {
        self.flush_debug_info();
        self.last_ip = self.ip();
        let name_index = if cx.strs.get(name) == [b'*' as u16] { 0 } else { self.utf8_sym(cx, name) };
        let index = if is_qualified && qualifiers.len() == 1 {
            let ns = self.add_namespace(cx, *qualifiers.last().unwrap());
            self.mn.add(factory::constant_qualified_name(name_index, ns, is_attr))
        } else {
            let set = self.make_namespace_set(cx, qualifiers);
            self.mn.add(factory::constant_multiname(name_index, set, is_attr))
        };
        if is_super {
            self.w_callsuper(index, size);
        } else if is_new {
            self.w_constructproperty(index, size);
        } else if is_lex {
            self.w_callproplex(index, size);
        } else {
            self.w_callproperty(index, size);
        }
        self.last_in = IKIND_OTHER;
    }

    /// `InvokeMethod(localDispatch, method_id, size)`.
    pub fn invoke_method(&mut self, local_dispatch: bool, method_id: i32, size: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        if local_dispatch {
            self.w_callmethod(method_id, size);
        } else {
            self.w_callstatic(method_id, size);
        }
    }

    /// `InvokeSuper(construct, size)`.
    pub fn invoke_super(&mut self, cx: &mut Cx, construct: bool, size: i32) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        if construct {
            self.w_constructsuper(size);
        } else {
            cx.internal_error("internal error in InvokeSuper()");
        }
    }

    /// `InvokeUnary(operator_id, size, data, used_def_namespaces, numberUsage)`.
    pub fn invoke_unary(&mut self, cx: &mut Cx, op: i32, data: i32, used_def: &[ObjId]) {
        self.flush_debug_info();
        self.last_in = IKIND_OTHER;
        match op {
            UNARY_TypeofOp_B => {
                let i = self.utf8_str("boolean");
                self.w_pushstring(i);
            }
            UNARY_TypeofOp_I | UNARY_TypeofOp_D | UNARY_TypeofOp_M => {
                let i = self.utf8_str("number");
                self.w_pushstring(i);
            }
            UNARY_TypeofOp_S => {
                let i = self.utf8_str("string");
                self.w_pushstring(i);
            }
            UNARY_TypeofOp_U => {
                let i = self.utf8_str("undefined");
                self.w_pushstring(i);
            }
            UNARY_TypeofOp => self.w_typeof(),
            UNARY_IncrementOp => self.w_increment(),
            UNARY_IncrementOp_I => self.w_increment_i(),
            UNARY_IncrementLocalOp => self.w_inclocal(data),
            UNARY_IncrementLocalOp_I => self.w_inclocal_i(data),
            UNARY_DecrementOp => self.w_decrement(),
            UNARY_DecrementOp_I => self.w_decrement_i(),
            UNARY_DecrementLocalOp => self.w_declocal(data),
            UNARY_DecrementLocalOp_I => self.w_declocal_i(data),
            UNARY_UnaryPlusOp_I => {}
            UNARY_UnaryPlusOp => self.w_convert_d(),
            UNARY_UnaryPlusOp_M => self.w_convert_m(),
            UNARY_UnaryMinusOp_I | UNARY_UnaryMinusOp => self.w_negate(),
            UNARY_LogicalNotOp_B | UNARY_LogicalNotOp_I | UNARY_LogicalNotOp => self.w_not(),
            UNARY_Put | UNARY_Get | UNARY_DeleteOp => {
                let set = self.make_namespace_set(cx, used_def);
                let index = self.mn.add(factory::constant_multiname_late(set, false));
                match op {
                    UNARY_Put => self.w_setproperty(index),
                    UNARY_Get => self.w_getproperty(index),
                    _ => self.w_delproperty(index),
                }
            }
            UNARY_HasMoreNames => self.w_hasnext(),
            UNARY_BitwiseNotOp_I | UNARY_BitwiseNotOp => self.w_bitnot(),
            UNARY_NextName => self.w_nextname(),
            UNARY_NextValue => self.w_nextvalue(),
            UNARY_ToXMLString => self.w_esc_xelem(),
            UNARY_ToXMLAttrString => self.w_esc_xattr(),
            UNARY_CheckFilterOp => self.w_check_filter(),
            _ => {}
        }
    }
}
