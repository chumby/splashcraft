//! Code generation: ports of ASC's `CodeGenerator`, `ActionBlockEmitter` and `ByteCodeFactory`.
//! ASC's constant names (`IF_false`, `BINARY_BinaryPlusOp`, …) are kept, so the modules that
//! match on them allow lowercase constants.

#[allow(non_upper_case_globals)]
pub mod abe;
#[allow(non_upper_case_globals)]
pub mod cg;
pub mod consts;
#[allow(non_upper_case_globals)]
pub mod factory;
pub mod rtconst;
