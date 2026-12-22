//! Syntax tree for ActionScript 1 and 2.

use crate::diag::Pos;

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
    pub end: u32,
    /// Written in parentheses (it matters to legacy 5.5 in a few places).
    pub paren: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Shl,
    Shr,
    UShr,
    BitAnd,
    BitOr,
    BitXor,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Lt,
    Gt,
    Le,
    Ge,
    InstanceOf,
    // SWF 4 string and logic operators.
    StrEq,
    StrNe,
    StrLt,
    StrGt,
    StrLe,
    StrGe,
    StrAdd,
    OldAnd,
    OldOr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Plus,
    Not,
    BitNot,
    TypeOf,
    Void,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicOp {
    And,
    Or,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Num(f64, String),
    Str(String),
    Bool(bool),
    Null,
    Undefined,
    This,
    Super,
    Ident(String),
    /// A SWF 4 slash path to a variable, like `/:x` or `../mc:x` (ActionScript 1).
    Path(String),
    Array(Vec<Expr>),
    Object(Vec<(String, Expr)>),
    Function(Box<Function>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    New(Box<Expr>, Vec<Expr>),
    Unary(UnOp, Box<Expr>),
    Delete(Box<Expr>),
    /// `++x`, `x--`, ...
    Update {
        inc: bool,
        prefix: bool,
        target: Box<Expr>,
    },
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Logical(LogicOp, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `a = b`, or `a op= b`.
    Assign(Option<BinOp>, Box<Expr>, Box<Expr>),
    /// `a, b` (only where the grammar allows it: `for` clauses, parentheses).
    Seq(Vec<Expr>),
}

/// A type annotation: a dotted name.
#[derive(Clone, Debug)]
pub struct TypeRef {
    pub name: String,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub ty: Option<TypeRef>,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: Option<String>,
    pub params: Vec<Param>,
    pub ret: Option<TypeRef>,
    /// `None` for declarations without a body (intrinsic classes, interfaces).
    pub body: Option<Vec<Stmt>>,
    pub pos: Pos,
    pub end: u32,
}

#[derive(Clone, Debug)]
pub struct VarDecl {
    pub name: String,
    pub ty: Option<TypeRef>,
    pub init: Option<Expr>,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub enum ForInit {
    Var(Vec<VarDecl>),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub enum ForInVar {
    Var(VarDecl),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Case {
    /// `None` for `default`.
    pub test: Option<Expr>,
    pub body: Vec<Stmt>,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub struct Catch {
    pub name: String,
    pub ty: Option<TypeRef>,
    pub body: Vec<Stmt>,
    pub pos: Pos,
}

/// One event of an `on (...)` or `onClipEvent (...)` handler.
#[derive(Clone, Debug)]
pub struct HandlerEvent {
    pub name: String,
    /// The key of `keyPress "<Key>"` or `keyPress "a"`.
    pub key: Option<String>,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub pos: Pos,
    pub end: u32,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Empty,
    Expr(Expr),
    Var(Vec<VarDecl>),
    Block(Vec<Stmt>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    For(Option<ForInit>, Option<Expr>, Option<Expr>, Box<Stmt>),
    ForIn(ForInVar, Expr, Box<Stmt>),
    Return(Option<Expr>),
    Break,
    Continue,
    Switch(Expr, Vec<Case>),
    Throw(Expr),
    Try(Vec<Stmt>, Vec<Catch>, Option<Vec<Stmt>>),
    With(Expr, Box<Stmt>),
    Function(Box<Function>),
    TellTarget(Expr, Box<Stmt>),
    /// `ifFrameLoaded ([scene,] frame) body`.
    IfFrameLoaded(Option<Expr>, Expr, Box<Stmt>),
    Import(String, Pos),
    Class(Box<ClassDef>),
    /// `on (...)`: button or clip mouse/key handler.
    On(Vec<HandlerEvent>, Vec<Stmt>),
    OnClipEvent(Vec<HandlerEvent>, Vec<Stmt>),
    /// `#initclip [order] ... #endinitclip`.
    InitClip(Option<u32>, Vec<Stmt>),
    /// `#strict` directive.
    Strict,
}

#[derive(Clone, Debug, Default)]
pub struct Modifiers {
    pub is_static: bool,
    pub is_public: bool,
    pub is_private: bool,
}

#[derive(Clone, Debug)]
pub enum MemberKind {
    Var(VarDecl),
    Method(Function),
    Getter(Function),
    Setter(Function),
}

#[derive(Clone, Debug)]
pub struct Member {
    pub mods: Modifiers,
    pub kind: MemberKind,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub struct ClassDef {
    pub name: String,
    pub is_interface: bool,
    pub is_dynamic: bool,
    pub is_intrinsic: bool,
    pub extends: Option<TypeRef>,
    /// For interfaces, the interfaces they extend.
    pub implements: Vec<TypeRef>,
    pub members: Vec<Member>,
    pub pos: Pos,
    pub end: u32,
}

impl Expr {
    pub fn new(kind: ExprKind, pos: Pos, end: u32) -> Self {
        Expr {
            kind,
            pos,
            end,
            paren: false,
        }
    }
}
