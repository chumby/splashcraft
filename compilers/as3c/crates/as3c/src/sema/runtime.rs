#![allow(non_upper_case_globals, dead_code)]
// Generated from ASC's RuntimeConstants.java (slot ids of the global operators and their
// method ids).
pub const SLOT_Global_start: i32 = -2;
pub const SLOT_Global_DeleteOp: i32 = -2;
pub const SLOT_Global_VoidOp: i32 = -3;
pub const SLOT_Global_TypeofOp: i32 = -4;
pub const SLOT_Global_TypeofOp_B: i32 = -5;
pub const SLOT_Global_TypeofOp_I: i32 = -6;
pub const SLOT_Global_TypeofOp_N: i32 = -7;
pub const SLOT_Global_TypeofOp_S: i32 = -8;
pub const SLOT_Global_TypeofOp_U: i32 = -9;
pub const SLOT_Global_IncrementOp: i32 = -10;
pub const SLOT_Global_IncrementOp_I: i32 = -11;
pub const SLOT_Global_IncrementLocalOp: i32 = -12;
pub const SLOT_Global_IncrementLocalOp_I: i32 = -13;
pub const SLOT_Global_DecrementOp: i32 = -14;
pub const SLOT_Global_DecrementOp_I: i32 = -15;
pub const SLOT_Global_DecrementLocalOp: i32 = -16;
pub const SLOT_Global_DecrementLocalOp_I: i32 = -17;
pub const SLOT_Global_UnaryPlusOp: i32 = -18;
pub const SLOT_Global_UnaryPlusOp_I: i32 = -19;
pub const SLOT_Global_UnaryPlusOp_M: i32 = -20;
pub const SLOT_Global_BinaryPlusOp: i32 = -21;
pub const SLOT_Global_BinaryPlusOp_II: i32 = -22;
pub const SLOT_Global_UnaryMinusOp: i32 = -22;
pub const SLOT_Global_UnaryMinusOp_I: i32 = -23;
pub const SLOT_Global_BinaryMinusOp: i32 = -24;
pub const SLOT_Global_BinaryMinusOp_II: i32 = -25;
pub const SLOT_Global_BitwiseNotOp: i32 = -25;
pub const SLOT_Global_BitwiseNotOp_I: i32 = -26;
pub const SLOT_Global_LogicalNotOp: i32 = -27;
pub const SLOT_Global_LogicalNotOp_B: i32 = -28;
pub const SLOT_Global_LogicalNotOp_I: i32 = -29;
pub const SLOT_Global_MultiplyOp: i32 = -30;
pub const SLOT_Global_MultiplyOp_II: i32 = -31;
pub const SLOT_Global_DivideOp: i32 = -31;
pub const SLOT_Global_ModulusOp: i32 = -32;
pub const SLOT_Global_LeftShiftOp: i32 = -33;
pub const SLOT_Global_LeftShiftOp_II: i32 = -34;
pub const SLOT_Global_RightShiftOp: i32 = -35;
pub const SLOT_Global_RightShiftOp_II: i32 = -36;
pub const SLOT_Global_UnsignedRightShiftOp: i32 = -37;
pub const SLOT_Global_UnsignedRightShiftOp_II: i32 = -38;
pub const SLOT_Global_LessThanOp: i32 = -39;
pub const SLOT_Global_GreaterThanOp: i32 = -40;
pub const SLOT_Global_LessThanOrEqualOp: i32 = -41;
pub const SLOT_Global_GreaterThanOrEqualOp: i32 = -42;
pub const SLOT_Global_InstanceofOp: i32 = -43;
pub const SLOT_Global_InOp: i32 = -44;
pub const SLOT_Global_IsOp: i32 = -45;
pub const SLOT_Global_IsLateOp: i32 = -46;
pub const SLOT_Global_EqualsOp: i32 = -47;
pub const SLOT_Global_EqualsOp_II: i32 = -48;
pub const SLOT_Global_NotEqualsOp: i32 = -49;
pub const SLOT_Global_NotEqualsOp_II: i32 = -50;
pub const SLOT_Global_StrictEqualsOp: i32 = -51;
pub const SLOT_Global_StrictEqualsOp_II: i32 = -52;
pub const SLOT_Global_StrictNotEqualsOp: i32 = -53;
pub const SLOT_Global_StrictNotEqualsOp_II: i32 = -54;
pub const SLOT_Global_BitwiseAndOp: i32 = -55;
pub const SLOT_Global_BitwiseAndOp_II: i32 = -56;
pub const SLOT_Global_BitwiseXorOp: i32 = -57;
pub const SLOT_Global_BitwiseXorOp_II: i32 = -58;
pub const SLOT_Global_BitwiseOrOp: i32 = -59;
pub const SLOT_Global_BitwiseOrOp_II: i32 = -60;
pub const SLOT_Global_LogicalAndOp: i32 = -61;
pub const SLOT_Global_LogicalAndOp_II: i32 = -62;
pub const SLOT_Global_LogicalOrOp: i32 = -63;
pub const SLOT_Global_LogicalOrOp_II: i32 = -64;
pub const SLOT_Global__cv: i32 = -65;
pub const SLOT_Global_AsOp: i32 = -66;
pub const SLOT_Global_AsLateOp: i32 = -67;
pub const SLOT_Global_TypeofOp_D: i32 = -68;
pub const SLOT_Global_TypeofOp_M: i32 = -69;
pub fn get_unary_op(slot_index: i32) -> i32 {
    match slot_index {
        -2 => 10,  // SLOT_Global_DeleteOp
        -3 => 11,  // SLOT_Global_VoidOp
        -4 => 12,  // SLOT_Global_TypeofOp
        -5 => 13,  // SLOT_Global_TypeofOp_B
        -6 => 14,  // SLOT_Global_TypeofOp_I
        -68 => 39, // SLOT_Global_TypeofOp_D
        -69 => 40, // SLOT_Global_TypeofOp_M
        -8 => 16,  // SLOT_Global_TypeofOp_S
        -9 => 17,  // SLOT_Global_TypeofOp_U
        -10 => 18, // SLOT_Global_IncrementOp
        -11 => 20, // SLOT_Global_IncrementOp_I
        -12 => 19, // SLOT_Global_IncrementLocalOp
        -13 => 21, // SLOT_Global_IncrementLocalOp_I
        -14 => 22, // SLOT_Global_DecrementOp
        -15 => 24, // SLOT_Global_DecrementOp_I
        -16 => 23, // SLOT_Global_DecrementLocalOp
        -17 => 25, // SLOT_Global_DecrementLocalOp_I
        -18 => 26, // SLOT_Global_UnaryPlusOp
        -19 => 27, // SLOT_Global_UnaryPlusOp_I
        -20 => 28, // SLOT_Global_UnaryPlusOp_M
        -22 => 29, // SLOT_Global_UnaryMinusOp
        -23 => 30, // SLOT_Global_UnaryMinusOp_I
        -25 => 31, // SLOT_Global_BitwiseNotOp
        -26 => 32, // SLOT_Global_BitwiseNotOp_I
        -27 => 33, // SLOT_Global_LogicalNotOp
        -28 => 34, // SLOT_Global_LogicalNotOp_B
        -29 => 35, // SLOT_Global_LogicalNotOp_I
        _ => {
            if slot_index <= SLOT_Global_start {
                slot_index
            } else {
                -1
            }
        }
    }
}
pub fn get_binary_op(slot_index: i32) -> i32 {
    match slot_index {
        -21 => 0,  // SLOT_Global_BinaryPlusOp
        -24 => 2,  // SLOT_Global_BinaryMinusOp
        -30 => 4,  // SLOT_Global_MultiplyOp
        -31 => 6,  // SLOT_Global_DivideOp
        -32 => 8,  // SLOT_Global_ModulusOp
        -33 => 10, // SLOT_Global_LeftShiftOp
        -34 => 11, // SLOT_Global_LeftShiftOp_II
        -35 => 12, // SLOT_Global_RightShiftOp
        -36 => 13, // SLOT_Global_RightShiftOp_II
        -37 => 14, // SLOT_Global_UnsignedRightShiftOp
        -38 => 15, // SLOT_Global_UnsignedRightShiftOp_II
        -39 => 16, // SLOT_Global_LessThanOp
        -40 => 18, // SLOT_Global_GreaterThanOp
        -41 => 20, // SLOT_Global_LessThanOrEqualOp
        -42 => 22, // SLOT_Global_GreaterThanOrEqualOp
        -43 => 24, // SLOT_Global_InstanceofOp
        -44 => 25, // SLOT_Global_InOp
        -45 => 26, // SLOT_Global_IsOp
        -46 => 27, // SLOT_Global_IsLateOp
        -66 => 48, // SLOT_Global_AsOp
        -67 => 49, // SLOT_Global_AsLateOp
        -47 => 28, // SLOT_Global_EqualsOp
        -48 => 29, // SLOT_Global_EqualsOp_II
        -49 => 30, // SLOT_Global_NotEqualsOp
        -50 => 31, // SLOT_Global_NotEqualsOp_II
        -51 => 32, // SLOT_Global_StrictEqualsOp
        -52 => 33, // SLOT_Global_StrictEqualsOp_II
        -53 => 34, // SLOT_Global_StrictNotEqualsOp
        -54 => 35, // SLOT_Global_StrictNotEqualsOp_II
        -55 => 36, // SLOT_Global_BitwiseAndOp
        -56 => 37, // SLOT_Global_BitwiseAndOp_II
        -57 => 38, // SLOT_Global_BitwiseXorOp
        -58 => 39, // SLOT_Global_BitwiseXorOp_II
        -59 => 40, // SLOT_Global_BitwiseOrOp
        -60 => 41, // SLOT_Global_BitwiseOrOp_II
        -61 => 42, // SLOT_Global_LogicalAndOp
        -62 => 43, // SLOT_Global_LogicalAndOp_II
        -63 => 45, // SLOT_Global_LogicalOrOp
        -64 => 46, // SLOT_Global_LogicalOrOp_II
        _ => {
            if slot_index <= SLOT_Global_start {
                slot_index
            } else {
                -1
            }
        }
    }
}
