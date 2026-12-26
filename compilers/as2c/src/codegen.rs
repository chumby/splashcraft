//! Code generation for scripts (frame actions, handlers, `#initclip`) and function bodies,
//! following legacy 5.5's output.

use crate::ast::*;
use crate::avm1::op;
use crate::classes::{Classes, MemberInfo, MemberKind2, NameScope};
use crate::diag::{Code, Error, Pos};
use crate::emit::{CatchVar, Func2, FuncHeader, Ins, Label, Val};
use crate::scope::{Analysis, FuncInfo};
use std::collections::{HashMap, HashSet};

/// Resolves scene names and frame labels for `gotoAndPlay("Scene 2", 1)` and the like.
/// `unit` is the `Unit::id` of the script being compiled, so the resolver knows which
/// timeline and scene it is on.
pub trait SceneResolver: Send + Sync {
    /// The 0-based global frame where the named scene starts. `None` reports
    /// `Scene '<name>' not found`.
    fn scene_start(&self, unit: &str, scene: &str) -> Option<u32>;
    /// The 0-based first frame of the scene after the one holding `unit`. `None` reports
    /// `nextScene() : there is no such scene`.
    fn next_scene(&self, unit: &str) -> Option<u32>;
    /// The 0-based first frame of the scene before the one holding `unit`.
    fn prev_scene(&self, unit: &str) -> Option<u32>;
    /// The 1-based absolute frame of a label, for `ifFrameLoaded("label")`. `None` gives frame 0,
    /// as legacy 5.5 does for a label it doesn't find.
    fn label_frame(&self, _unit: &str, _label: &str) -> Option<u32> {
        None
    }
}

#[derive(Clone, Debug, Default)]
pub enum TraceMode {
    #[default]
    Normal,
    Omit,
    Function(String),
}

pub struct Config<'a> {
    pub version: u8,
    pub as1: bool,
    pub trace: TraceMode,
    pub scenes: Option<&'a dyn SceneResolver>,
    /// The id of the unit being compiled (for the scene resolver).
    pub unit: String,
    /// Lowest SWF version that gets DefineFunction2 (6 for legacy 5/5.5, 7 for legacy 8/3).
    pub min_function2: u8,
    /// Classes and name resolution; `None` compiles without any type knowledge.
    pub env: Option<Env<'a>>,
    pub rules: crate::scope::CountRules,
    /// Unoptimized output, as legacy 5.5's Debug Movie writes it.
    pub debug: bool,
    /// Note source lines (`Ins::Line`) without changing the code.
    pub lines: bool,
    /// Imitate legacy 8 / legacy 3 where they differ from legacy 5.5.
    pub legacy8: bool,
}

impl std::fmt::Debug for Config<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("version", &self.version)
            .field("as1", &self.as1)
            .field("unit", &self.unit)
            .field("scenes", &self.scenes.is_some())
            .field("debug", &self.debug)
            .finish_non_exhaustive()
    }
}

/// What the code being compiled can see of the classes.
#[derive(Debug)]
pub struct Env<'a> {
    pub classes: &'a Classes,
    pub scope: NameScope,
    /// The class whose methods are being compiled.
    pub class: Option<String>,
}

/// Movie clip property names, by GetProperty index.
pub const PROPERTIES: [&str; 22] = [
    "_x",
    "_y",
    "_xscale",
    "_yscale",
    "_currentframe",
    "_totalframes",
    "_alpha",
    "_visible",
    "_width",
    "_height",
    "_rotation",
    "_target",
    "_framesloaded",
    "_name",
    "_droptarget",
    "_url",
    "_highquality",
    "_focusrect",
    "_soundbuftime",
    "_quality",
    "_xmouse",
    "_ymouse",
];

const MATH_CONSTS: [(&str, f64); 8] = [
    ("E", std::f64::consts::E),
    ("LN10", std::f64::consts::LN_10),
    ("LN2", std::f64::consts::LN_2),
    ("LOG10E", std::f64::consts::LOG10_E),
    ("LOG2E", std::f64::consts::LOG2_E),
    ("PI", std::f64::consts::PI),
    ("SQRT1_2", std::f64::consts::FRAC_1_SQRT_2),
    ("SQRT2", std::f64::consts::SQRT_2),
];

const KEY_CONSTS: [(&str, i32); 19] = [
    ("ALT", 18),
    ("BACKSPACE", 8),
    ("CAPSLOCK", 20),
    ("CONTROL", 17),
    ("DELETEKEY", 46),
    ("DOWN", 40),
    ("END", 35),
    ("ENTER", 13),
    ("ESCAPE", 27),
    ("HOME", 36),
    ("INSERT", 45),
    ("LEFT", 37),
    ("PGDN", 34),
    ("PGUP", 33),
    ("RIGHT", 39),
    ("SHIFT", 16),
    ("SPACE", 32),
    ("TAB", 9),
    ("UP", 38),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LoopKind {
    Loop,
    ForIn,
    Switch,
}

#[derive(Debug)]
struct LoopCtx {
    kind: LoopKind,
    brk: Label,
    cont: Option<Label>,
    /// For `for in`: whether a `break` needs the stack-cleanup code.
    used_break: bool,
}

/// The function being compiled (or the frame-level code).
#[derive(Default, Debug)]
struct FnCtx {
    info: Option<FuncInfo>,
    loops: Vec<LoopCtx>,
    /// Declared types of locals and parameters (full class names).
    types: HashMap<String, Option<String>>,
    /// Parameter names.
    params: HashSet<String>,
    /// Register locals already declared (`var x;` again stores nothing: legacy 5.5's
    /// mx.core.UIObject.__getTextFormat declares `var j` twice).
    declared: HashSet<String>,
    /// Compiling an instance variable's initial value (set on the prototype): another instance
    /// member is `<class>.prototype.x` (legacy 5.5's mx.controls.SimpleButton: `var
    /// rolloverSkin:Object = frs;`).
    proto_init: bool,
    /// Compiling a static method (or a function outside any class method).
    is_static: bool,
    /// A class method itself (not a function nested in one).
    is_method: bool,
    /// DefineFunction register caching: cached names, and the exit label.
    cache: HashMap<String, u8>,
    exit: Option<(Label, bool)>,
}

#[derive(Debug)]
pub struct Gen<'a> {
    pub cfg: Config<'a>,
    next_label: Label,
    fns: Vec<FnCtx>,
    /// Layouts of the functions being compiled, by function address.
    layouts: HashMap<usize, FuncInfo>,
    /// Names of functions declared in the unit: they shadow the global functions that aren't
    /// actions of their own (`check::action`).
    pub script_functions: HashSet<String>,
    pub errors: Vec<Error>,
    direct_getters: bool,
    direct_setters: bool,
    with_depth: u32,
}

fn num_val(v: f64) -> Val {
    if v == v.trunc() && v >= i32::MIN as f64 && v <= i32::MAX as f64 && v != 0.0 {
        Val::Int(v as i32)
    } else if v == 0.0 {
        Val::Double(0.0)
    } else {
        Val::Double(v)
    }
}

/// A count of arguments or elements: 0 is pushed as a double like any 0.
fn count_val(n: usize) -> Val {
    num_val(n as f64)
}

fn prop_index(name: &str, ci: bool) -> Option<usize> {
    PROPERTIES.iter().position(|p| {
        if ci {
            p.eq_ignore_ascii_case(name)
        } else {
            *p == name
        }
    })
}

/// A constant expression's value, for folding.
#[derive(Clone, Debug, PartialEq)]
enum Const {
    Num(f64),
    Str(String),
}

impl<'a> Gen<'a> {
    pub fn new(cfg: Config<'a>) -> Self {
        Gen {
            cfg,
            next_label: 0,
            fns: vec![FnCtx {
                is_static: true,
                ..FnCtx::default()
            }],
            layouts: HashMap::new(),
            script_functions: HashSet::new(),
            errors: Vec::new(),
            direct_getters: true,
            direct_setters: true,
            with_depth: 0,
        }
    }

    fn label(&mut self) -> Label {
        self.next_label += 1;
        self.next_label
    }

    fn prop(&self, n: &str) -> Option<usize> {
        if self.with_depth > 0 {
            return None;
        }
        prop_index(n, self.props_ci())
    }

    fn props_ci(&self) -> bool {
        self.cfg.version <= 6 || self.cfg.as1
    }

    fn cur(&mut self) -> &mut FnCtx {
        self.fns.last_mut().unwrap()
    }

    fn reg_of(&self, name: &str) -> Option<u8> {
        let f = self.fns.last().unwrap();
        if let Some(r) = f.cache.get(name) {
            return Some(*r);
        }
        let info = f.info.as_ref()?;
        if !info.v2 {
            return None;
        }
        info.regs
            .get(name)
            .copied()
            .or_else(|| info.preload.get(name).copied())
    }

    fn error(&mut self, code: Code, msg: impl Into<String>, pos: Pos) {
        self.errors.push(Error::new(code, msg, pos));
    }

    // ---- statements ----

    /// Compiles a statement list, hoisting function declarations to its start.
    pub fn block(&mut self, out: &mut Vec<Ins>, stmts: &[Stmt]) {
        // Declared types are known before the code that uses them (functions are hoisted).
        let mut decls = Vec::new();
        collect_var_types(stmts, &mut decls);
        for (n, t) in decls {
            if !self.cur().types.contains_key(&n) {
                let ty = self.resolve_type_name(&t);
                self.cur().types.insert(n, ty);
            }
        }
        for s in stmts {
            if let StmtKind::Function(f) = &s.kind {
                self.function_decl(out, f);
            }
        }
        for s in stmts {
            if !matches!(s.kind, StmtKind::Function(_)) {
                self.stmt(out, s);
            }
        }
    }

    pub fn collect_functions(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            if let StmtKind::Function(f) = &s.kind
                && let Some(n) = &f.name
            {
                self.script_functions.insert(n.clone());
            }
        }
    }

    fn sub(&mut self, out: &mut Vec<Ins>, s: &Stmt) {
        match &s.kind {
            StmtKind::Block(b) => self.block(out, b),
            _ => self.block(out, std::slice::from_ref(s)),
        }
    }

    fn stmt(&mut self, out: &mut Vec<Ins>, s: &Stmt) {
        // Permit debugging: each statement's line, where its code starts (not for ones made
        // here, such as a constructor's implicit `super()`, which have no length).
        if (self.cfg.debug || self.cfg.lines)
            && s.end > s.pos.offset
            && !matches!(
                s.kind,
                StmtKind::Empty | StmtKind::Import(..) | StmtKind::Function(_) | StmtKind::Block(_)
            )
        {
            out.push(Ins::Line(s.pos));
        }
        match &s.kind {
            StmtKind::Empty | StmtKind::Import(..) | StmtKind::Function(_) => {}
            StmtKind::Strict => out.push(Ins::Act(op::STRICT_MODE, vec![1])),
            StmtKind::Expr(e) => self.expr_stmt(out, e),
            StmtKind::Var(vs) => {
                for v in vs {
                    self.var_decl(out, v);
                }
            }
            StmtKind::Block(b) => self.block(out, b),
            StmtKind::If(c, t, e) if const_bool(c).is_some() => {
                // A constant condition keeps only the branch taken.
                if const_bool(c).unwrap() {
                    self.sub(out, t);
                } else if let Some(e) = e {
                    self.sub(out, e);
                }
            }
            StmtKind::While(c, _) if const_bool(c) == Some(false) => {}
            StmtKind::If(c, t, e) => {
                let else_l = self.label();
                self.cond_not(out, c);
                out.push(Ins::If(else_l));
                self.sub(out, t);
                if let Some(e) = e {
                    let end = self.label();
                    out.push(Ins::Jump(end));
                    out.push(Ins::Label(else_l));
                    self.sub(out, e);
                    out.push(Ins::Label(end));
                } else {
                    out.push(Ins::Label(else_l));
                }
            }
            StmtKind::While(c, b) => {
                let top = self.label();
                let end = self.label();
                out.push(Ins::Label(top));
                self.cond_not(out, c);
                out.push(Ins::If(end));
                self.loop_body(out, b, LoopKind::Loop, end, Some(top));
                out.push(Ins::Jump(top));
                out.push(Ins::Label(end));
            }
            StmtKind::DoWhile(b, c) => {
                let top = self.label();
                let cond = self.label();
                let end = self.label();
                out.push(Ins::Label(top));
                self.loop_body(out, b, LoopKind::Loop, end, Some(cond));
                out.push(Ins::Label(cond));
                self.expr(out, c);
                out.push(Ins::If(top));
                out.push(Ins::Label(end));
            }
            StmtKind::For(init, c, u, b) => {
                match init {
                    Some(ForInit::Var(vs)) => {
                        for v in vs {
                            self.var_decl(out, v);
                        }
                    }
                    Some(ForInit::Expr(e)) => self.expr_stmt(out, e),
                    None => {}
                }
                let top = self.label();
                let cont = self.label();
                let end = self.label();
                out.push(Ins::Label(top));
                if let Some(c) = c {
                    self.cond_not(out, c);
                    out.push(Ins::If(end));
                }
                self.loop_body(out, b, LoopKind::Loop, end, Some(cont));
                out.push(Ins::Label(cont));
                if let Some(u) = u {
                    self.expr_stmt(out, u);
                }
                out.push(Ins::Jump(top));
                out.push(Ins::Label(end));
            }
            StmtKind::ForIn(v, o, b) => self.for_in(out, v, o, b),
            StmtKind::Return(e) => {
                // Leave any enclosing for-in loops: drop their enumeration values.
                let n = self
                    .cur()
                    .loops
                    .iter()
                    .filter(|l| l.kind == LoopKind::ForIn)
                    .count();
                for _ in 0..n {
                    let l = self.label();
                    out.push(Ins::Label(l));
                    out.push(Ins::Push(vec![Val::Null]));
                    out.push(Ins::Op(op::EQUALS2));
                    out.push(Ins::Op(op::NOT));
                    out.push(Ins::If(l));
                }
                let exit = self.fns.last().unwrap().exit;
                match (exit, e) {
                    (Some((l, true)), Some(e)) => {
                        self.expr(out, e);
                        out.push(Ins::Jump(l));
                    }
                    (Some((l, true)), None) => {
                        out.push(Ins::Push(vec![Val::Undef]));
                        out.push(Ins::Jump(l));
                    }
                    (Some((l, false)), _) => out.push(Ins::Jump(l)),
                    (None, Some(e)) => {
                        self.expr(out, e);
                        out.push(Ins::Op(op::RETURN));
                    }
                    (None, None) => {
                        out.push(Ins::Push(vec![Val::Undef]));
                        out.push(Ins::Op(op::RETURN));
                    }
                }
            }
            StmtKind::Break => {
                let Some(l) = self.cur().loops.last_mut() else {
                    return;
                };
                if l.kind == LoopKind::ForIn {
                    l.used_break = true;
                }
                out.push(Ins::Jump(l.brk));
            }
            StmtKind::Continue => {
                let target = self.cur().loops.iter().rev().find_map(|l| l.cont);
                if let Some(t) = target {
                    out.push(Ins::Jump(t));
                }
            }
            StmtKind::Switch(v, cases) => self.switch(out, v, cases),
            StmtKind::Throw(e) => {
                self.expr(out, e);
                out.push(Ins::Op(op::THROW));
            }
            StmtKind::Try(b, c, f) => self.try_stmt(out, b, c, f.as_deref(), s.pos),
            StmtKind::With(o, b) => {
                self.expr(out, o);
                let mut body = Vec::new();
                self.with_depth += 1;
                self.sub(&mut body, b);
                self.with_depth -= 1;
                out.push(Ins::With(body));
            }
            StmtKind::TellTarget(t, b) => {
                // A nested tellTarget saves and restores the current target.
                match &t.kind {
                    ExprKind::Str(s) => {
                        out.push(Ins::Act(op::SET_TARGET, cstr(s, self.cfg.version)))
                    }
                    _ => {
                        self.expr(out, t);
                        out.push(Ins::Op(op::SET_TARGET2));
                    }
                }
                self.sub(out, b);
                out.push(Ins::Act(op::SET_TARGET, vec![0]));
            }
            StmtKind::IfFrameLoaded(scene, frame, b) => {
                self.if_frame_loaded(out, scene.as_ref(), frame, b)
            }
            StmtKind::Class(c) => {
                self.error(
                    Code::ClassDefinition,
                    "Classes may only be defined in external ActionScript 2.0 class scripts.",
                    c.pos,
                );
            }
            StmtKind::On(..) => self.error(
                Code::Handler,
                "Mouse events are permitted only for button instances",
                s.pos,
            ),
            StmtKind::OnClipEvent(..) => self.error(
                Code::Handler,
                "Clip events are permitted only for movie clip instances",
                s.pos,
            ),
            StmtKind::InitClip(..) => self.error(
                Code::Directive,
                "#initclip/#endinitclip only allowed on frame 1 of Movie Clip symbols.",
                s.pos,
            ),
        }
    }

    /// Pushes the negation of a condition (a constant boolean is folded).
    fn cond_not(&mut self, out: &mut Vec<Ins>, c: &Expr) {
        if let ExprKind::Bool(b) = c.kind {
            out.push(Ins::Push(vec![Val::Bool(!b)]));
            return;
        }
        self.expr(out, c);
        out.push(Ins::Op(op::NOT));
    }

    fn loop_body(
        &mut self,
        out: &mut Vec<Ins>,
        b: &Stmt,
        kind: LoopKind,
        brk: Label,
        cont: Option<Label>,
    ) {
        self.cur().loops.push(LoopCtx {
            kind,
            brk,
            cont,
            used_break: false,
        });
        self.sub(out, b);
        self.cur().loops.pop();
    }

    fn var_decl(&mut self, out: &mut Vec<Ins>, v: &VarDecl) {
        let ty = v.ty.as_ref().and_then(|t| self.resolve_type_name(&t.name));
        if let Some(t) = &v.ty {
            self.check_type_exists(&t.name, t.pos);
        }
        self.cur().types.insert(v.name.clone(), ty);
        if let Some(r) = self.reg_of(&v.name) {
            let again = !self.cur().declared.insert(v.name.clone());
            match &v.init {
                Some(e) => self.expr(out, e),
                None if again => return,
                None => out.push(Ins::Push(vec![Val::Undef])),
            }
            out.push(Ins::Act(op::STORE_REGISTER, vec![r]));
            out.push(Ins::Op(op::POP));
            return;
        }
        out.push(Ins::Push(vec![Val::Str(v.name.clone())]));
        match &v.init {
            Some(e) => {
                self.expr(out, e);
                out.push(Ins::Op(op::DEFINE_LOCAL));
            }
            None => out.push(Ins::Op(op::DEFINE_LOCAL2)),
        }
    }

    fn for_in(&mut self, out: &mut Vec<Ins>, v: &ForInVar, o: &Expr, b: &Stmt) {
        if self.cfg.version < 6 {
            // SWF 5's action takes the object's name, not the object.
            self.enumerate_name(out, o);
            out.push(Ins::Op(op::ENUMERATE));
        } else {
            self.expr(out, o);
            out.push(Ins::Op(op::ENUMERATE2));
        }
        let top = self.label();
        let end = self.label();
        let brk = self.label();
        out.push(Ins::Label(top));
        out.push(Ins::Act(op::STORE_REGISTER, vec![0]));
        out.push(Ins::Push(vec![Val::Null]));
        out.push(Ins::Op(op::EQUALS2));
        out.push(Ins::If(end));
        match v {
            ForInVar::Var(d) => {
                if let Some(r) = self.reg_of(&d.name) {
                    out.push(Ins::Push(vec![Val::Reg(0)]));
                    out.push(Ins::Act(op::STORE_REGISTER, vec![r]));
                    out.push(Ins::Op(op::POP));
                } else {
                    out.push(Ins::Push(vec![Val::Str(d.name.clone()), Val::Reg(0)]));
                    out.push(Ins::Op(op::DEFINE_LOCAL));
                }
            }
            ForInVar::Expr(e) => {
                self.assign_from(
                    out,
                    e,
                    &mut |_g, out| out.push(Ins::Push(vec![Val::Reg(0)])),
                    false,
                );
            }
        }
        self.cur().loops.push(LoopCtx {
            kind: LoopKind::ForIn,
            brk,
            cont: Some(top),
            used_break: false,
        });
        self.sub(out, b);
        let l = self.cur().loops.pop().unwrap();
        out.push(Ins::Jump(top));
        if l.used_break {
            out.push(Ins::Label(brk));
            out.push(Ins::Push(vec![Val::Null]));
            out.push(Ins::Op(op::EQUALS2));
            out.push(Ins::Op(op::NOT));
            out.push(Ins::If(brk));
        }
        out.push(Ins::Label(end));
    }

    /// Pushes the name of an object for SWF 5's Enumerate: `o.p` is "o.p", `o[n].p` is
    /// "o." add n add "." add "p". What has no name (a call, a literal) is pushed as it is, as
    /// legacy 5.5 does; the loop then does nothing.
    fn enumerate_name(&mut self, out: &mut Vec<Ins>, o: &Expr) {
        if let Some(name) = self.name_parts(out, o) {
            out.push(Ins::Push(vec![Val::Str(name)]));
        }
    }

    /// The name of `e` if it is known now; else pushes it.
    fn name_parts(&mut self, out: &mut Vec<Ins>, e: &Expr) -> Option<String> {
        let (base, index) = match &e.kind {
            ExprKind::This => return Some("this".into()),
            ExprKind::Ident(n) => return Some(n.clone()),
            ExprKind::Path(p) => return Some(p.clone()),
            ExprKind::Call(f, args) => {
                if let (ExprKind::Ident(n), [name]) = (&f.kind, &args[..])
                    && n.eq_ignore_ascii_case("eval")
                {
                    if let ExprKind::Str(s) = &name.kind {
                        return Some(s.clone());
                    }
                    self.expr(out, name);
                } else {
                    self.expr(out, e);
                }
                return None;
            }
            ExprKind::Member(base, name) => (base, Ok(name.clone())),
            ExprKind::Index(base, i) => match &i.kind {
                ExprKind::Str(s) => (base, Ok(s.clone())),
                ExprKind::Num(n, _) if n.fract() == 0.0 && n.abs() < 1e9 => {
                    (base, Ok(format!("{}", *n as i64)))
                }
                _ => (base, Err(i)),
            },
            _ => {
                self.expr(out, e);
                return None;
            }
        };
        match (self.name_parts(out, base), index) {
            (Some(b), Ok(name)) => return Some(format!("{b}.{name}")),
            (Some(b), Err(i)) => {
                out.push(Ins::Push(vec![Val::Str(format!("{b}."))]));
                self.expr(out, i);
            }
            (None, index) => {
                out.push(Ins::Push(vec![Val::Str(".".into())]));
                out.push(Ins::Op(op::STRING_ADD));
                match index {
                    Ok(name) => out.push(Ins::Push(vec![Val::Str(name)])),
                    Err(i) => self.expr(out, i),
                }
            }
        }
        out.push(Ins::Op(op::STRING_ADD));
        None
    }

    fn switch(&mut self, out: &mut Vec<Ins>, v: &Expr, cases: &[Case]) {
        let end = self.label();
        let labels: Vec<Label> = cases.iter().map(|_| self.label()).collect();
        let has_case = cases.iter().any(|c| c.test.is_some());
        if has_case {
            self.expr(out, v);
            out.push(Ins::Act(op::STORE_REGISTER, vec![0]));
            let mut first = true;
            for (k, c) in cases.iter().enumerate() {
                if let Some(t) = &c.test {
                    if !first {
                        out.push(Ins::Push(vec![Val::Reg(0)]));
                    }
                    first = false;
                    self.expr(out, t);
                    out.push(Ins::Op(if self.cfg.version < 6 {
                        op::EQUALS2
                    } else {
                        op::STRICT_EQUALS
                    }));
                    out.push(Ins::If(labels[k]));
                }
            }
        }
        match cases.iter().position(|c| c.test.is_none()) {
            Some(d) => out.push(Ins::Jump(labels[d])),
            None => out.push(Ins::Jump(end)),
        }
        self.cur().loops.push(LoopCtx {
            kind: LoopKind::Switch,
            brk: end,
            cont: None,
            used_break: false,
        });
        for (k, c) in cases.iter().enumerate() {
            out.push(Ins::Label(labels[k]));
            self.block(out, &c.body);
        }
        self.cur().loops.pop();
        out.push(Ins::Label(end));
    }

    fn try_stmt(
        &mut self,
        out: &mut Vec<Ins>,
        b: &[Stmt],
        catches: &[Catch],
        f: Option<&[Stmt]>,
        pos: Pos,
    ) {
        if self.cfg.version < 7 {
            self.error(
                Code::Version,
                "try/catch/finally is only supported when publishing to SWF version 7 or later.",
                pos,
            );
        }
        let after = self.label();
        let mut body = Vec::new();
        self.block(&mut body, b);
        let mut catch_ins = None;
        let mut var = CatchVar::Name(String::new());
        if let Some(c0) = catches.first() {
            body.push(Ins::Jump(after));
            let typed = catches.iter().any(|c| c.ty.is_some());
            let mut cb = Vec::new();
            if !typed {
                var = match self.reg_of(&c0.name) {
                    Some(r) => CatchVar::Reg(r),
                    None => CatchVar::Name(c0.name.clone()),
                };
                self.block(&mut cb, &c0.body);
            } else {
                // Typed clauses: the value is caught in register 0 and tested against each
                // type; the first that matches binds it.
                var = CatchVar::Reg(0);
                for c in catches {
                    match &c.ty {
                        Some(t) => {
                            let next = self.label();
                            self.type_expr(&mut cb, &t.name);
                            cb.push(Ins::Push(vec![Val::Reg(0)]));
                            cb.push(Ins::Op(op::CAST_OP));
                            cb.push(Ins::Op(op::PUSH_DUPLICATE));
                            cb.push(Ins::Push(vec![Val::Null]));
                            cb.push(Ins::Op(op::EQUALS2));
                            cb.push(Ins::If(next));
                            cb.push(Ins::Push(vec![Val::Str(c.name.clone())]));
                            cb.push(Ins::Op(op::STACK_SWAP));
                            cb.push(Ins::Op(op::DEFINE_LOCAL));
                            self.block(&mut cb, &c.body);
                            cb.push(Ins::Jump(after));
                            cb.push(Ins::Label(next));
                            cb.push(Ins::Op(op::POP));
                        }
                        None => {
                            cb.push(Ins::Push(vec![Val::Str(c.name.clone()), Val::Reg(0)]));
                            cb.push(Ins::Op(op::DEFINE_LOCAL));
                            self.block(&mut cb, &c.body);
                            cb.push(Ins::Jump(after));
                        }
                    }
                }
                if catches.last().is_some_and(|c| c.ty.is_some()) {
                    cb.push(Ins::Push(vec![Val::Reg(0)]));
                    cb.push(Ins::Op(op::THROW));
                }
                catch_ins = Some(cb);
                cb = Vec::new();
                let _ = &mut cb;
            }
            if catch_ins.is_none() {
                catch_ins = Some(cb);
            }
        }
        let fin = f.map(|f| {
            let mut fb = vec![Ins::Label(after)];
            self.block(&mut fb, f);
            fb
        });
        let has_fin = fin.is_some();
        out.push(Ins::Try {
            var,
            body,
            catch: catch_ins,
            finally: fin,
        });
        if !has_fin {
            out.push(Ins::Label(after));
        }
    }

    /// Reports a type annotation that names no class.
    fn check_type_exists(&mut self, name: &str, pos: Pos) {
        if name == "Void" || self.cfg.env.is_none() {
            return;
        }
        if self.resolve_type_name(name).is_some() {
            return;
        }
        let env = self.cfg.env.as_ref().unwrap();
        // Classes of legacy 5.5's own `mx` packages may not be on the class path: don't fail on
        // what may come from them.
        if name.starts_with("mx.")
            || env.scope.wildcards.iter().any(|w| w.starts_with("mx"))
            || env
                .scope
                .imports
                .get(name)
                .is_some_and(|f| f.starts_with("mx."))
        {
            return;
        }
        self.error(
            Code::ClassNotFound,
            format!("The class or interface '{name}' could not be loaded."),
            pos,
        );
    }

    fn resolve_type_name(&self, n: &str) -> Option<String> {
        let env = self.cfg.env.as_ref()?;
        env.classes.resolve_loaded(n, &env.scope)
    }

    /// Pushes a class by its dotted name.
    fn type_expr(&mut self, out: &mut Vec<Ins>, name: &str) {
        let full = self
            .cfg
            .env
            .as_ref()
            .and_then(|e| e.classes.resolve_loaded(name, &e.scope))
            .unwrap_or_else(|| name.to_string());
        self.qualified(out, &full);
    }

    /// Pushes `a.b.C` as a variable lookup followed by member lookups.
    fn qualified(&mut self, out: &mut Vec<Ins>, full: &str) {
        let mut parts = full.split('.');
        let first = parts.next().unwrap_or("");
        self.name(out, first);
        for p in parts {
            out.push(Ins::Push(vec![Val::Str(p.to_string())]));
            out.push(Ins::Op(op::GET_MEMBER));
        }
    }

    /// A scene's start frame through the resolver. Without a resolver the scene counts as
    /// starting at frame 0; a resolver that doesn't know the scene is an error.
    fn scene_start(&mut self, scene: &str, pos: Pos) -> Option<u32> {
        let r = self.cfg.scenes?;
        let f = r.scene_start(&self.cfg.unit, scene);
        if f.is_none() {
            self.error(Code::Semantic, format!("Scene '{scene}' not found"), pos);
        }
        f
    }

    fn if_frame_loaded(
        &mut self,
        out: &mut Vec<Ins>,
        scene: Option<&Expr>,
        frame: &Expr,
        b: &Stmt,
    ) {
        let base = match scene {
            Some(Expr {
                kind: ExprKind::Str(s),
                pos,
                ..
            }) => self.scene_start(s, *pos).unwrap_or(0),
            _ => 0,
        };
        let mut body = Vec::new();
        self.sub(&mut body, b);
        match &frame.kind {
            ExprKind::Num(n, _) => {
                let f = (*n as i64 - 1 + base as i64).max(0) as u16;
                out.push(Ins::WaitForFrame(f, body));
            }
            ExprKind::Str(l) => {
                let f = self
                    .cfg
                    .scenes
                    .and_then(|r| r.label_frame(&self.cfg.unit, l))
                    .map(|f| f.saturating_sub(1))
                    .unwrap_or(0) as u16;
                out.push(Ins::WaitForFrame(f, body));
            }
            _ => {
                self.expr(out, frame);
                out.push(Ins::Push(vec![num_val(base as f64)]));
                out.push(Ins::Op(op::ADD2));
                out.push(Ins::WaitForFrame2(body));
            }
        }
    }

    // ---- functions ----

    fn function_decl(&mut self, out: &mut Vec<Ins>, f: &Function) {
        self.function(out, f);
    }

    /// Emits DefineFunction(2) for a function (named or not).
    pub fn function(&mut self, out: &mut Vec<Ins>, f: &Function) {
        self.function_in(out, f, None, false);
    }

    /// Emits a function; `class_method` is `Some(is_static)` for a class's methods.
    pub fn function_in(
        &mut self,
        out: &mut Vec<Ins>,
        f: &Function,
        class_method: Option<bool>,
        _ctor: bool,
    ) {
        let key = f as *const Function as usize;
        if !self.layouts.contains_key(&key) {
            let lookup = |n: &str| -> Option<bool> {
                let env = self.cfg.env.as_ref()?;
                let c = env.class.as_ref()?;
                env.classes.find_member(c, n).map(|(_, m)| m.is_static)
            };
            let has_class = self.cfg.env.as_ref().is_some_and(|e| e.class.is_some());
            let clip = |n: &str| class_method != Some(true) && self.clip_method(n);
            let l = Analysis::layout(
                f,
                self.cfg.version,
                if has_class { Some(&lookup) } else { None },
                if has_class { Some(&clip) } else { None },
                self.cfg.rules,
            );
            self.layouts.extend(l);
        }
        let mut info = self.layouts.get(&key).cloned().unwrap_or_default();
        if self.cfg.version < self.cfg.min_function2 || self.cfg.debug {
            info.v2 = false;
        }
        let name = f.name.clone().unwrap_or_default();
        let header = if info.v2 {
            FuncHeader {
                name,
                v2: Some(Func2 {
                    nregs: info.nregs,
                    flags: info.flags,
                }),
                params: f
                    .params
                    .iter()
                    .zip(&info.param_regs)
                    .map(|(p, r)| (*r, p.name.clone()))
                    .collect(),
            }
        } else {
            FuncHeader {
                name,
                v2: None,
                params: f.params.iter().map(|p| (0, p.name.clone())).collect(),
            }
        };
        let is_static = class_method.unwrap_or_else(|| self.fns.last().unwrap().is_static);
        let mut types = HashMap::new();
        for p in &f.params {
            let t = p.ty.as_ref().and_then(|t| self.resolve_type_name(&t.name));
            types.insert(p.name.clone(), t);
        }
        let params = f.params.iter().map(|p| p.name.clone()).collect();
        for p in &f.params {
            if let Some(t) = &p.ty {
                self.check_type_exists(&t.name, t.pos);
            }
        }
        let caching = self.cfg.legacy8
            && !info.v2
            && self.cfg.version < 7
            && !self.cfg.debug
            && info.cache_n > 0
            && !self.cfg.rules.no_cache;
        let (cache, n, returns_value) = if caching {
            (
                info.cache.iter().cloned().collect::<HashMap<_, _>>(),
                info.cache_n,
                info.returns_value,
            )
        } else {
            (HashMap::new(), 0, false)
        };
        let cached_list = if caching {
            info.cache.clone()
        } else {
            Vec::new()
        };
        let exit = if caching {
            Some((self.label(), returns_value))
        } else {
            None
        };
        self.fns.push(FnCtx {
            info: Some(info),
            loops: Vec::new(),
            types,
            params,
            declared: HashSet::new(),
            proto_init: false,
            is_static,
            is_method: class_method.is_some(),
            cache,
            exit,
        });
        let mut body = Vec::new();
        if caching {
            // Save registers 1..n, then load the cached arguments and preloadable names.
            body.push(Ins::Push((1..=n).map(Val::Reg).collect()));
            // The save is not merged with what follows.
            let barrier = self.label();
            body.push(Ins::Label(barrier));
            for (name, r) in &cached_list {
                let is_param = f.params.iter().any(|p| &p.name == name);
                if is_param || matches!(name.as_str(), "this" | "_root" | "_parent" | "_global") {
                    body.push(Ins::Push(vec![Val::Str(name.clone())]));
                    body.push(Ins::Op(op::GET_VARIABLE));
                    body.push(Ins::Act(op::STORE_REGISTER, vec![*r]));
                    body.push(Ins::Op(op::POP));
                }
            }
        }
        if let Some(b) = &f.body {
            self.block(&mut body, b);
        }
        if let Some((exit, value)) = exit {
            if value {
                body.push(Ins::Push(vec![Val::Undef]));
                body.push(Ins::Label(exit));
                body.push(Ins::Act(op::STORE_REGISTER, vec![0]));
                body.push(Ins::Op(op::POP));
            } else {
                body.push(Ins::Label(exit));
            }
            for r in (1..=n).rev() {
                body.push(Ins::Act(op::STORE_REGISTER, vec![r]));
                body.push(Ins::Op(op::POP));
            }
            if value {
                body.push(Ins::Push(vec![Val::Reg(0)]));
                body.push(Ins::Op(op::RETURN));
            }
        }
        self.fns.pop();
        out.push(Ins::Function(Box::new(header), body));
    }

    // ---- expressions ----

    fn expr_stmt(&mut self, out: &mut Vec<Ins>, e: &Expr) {
        match &e.kind {
            // `c ? a : b;` as a statement: each branch is a statement.
            ExprKind::Cond(c, a, b)
                if self.constant(e).is_none()
                    && self.is_member_action_call(a)
                    && self.is_member_action_call(b) =>
            {
                let t = self.label();
                let end = self.label();
                self.expr(out, c);
                out.push(Ins::If(t));
                self.expr_stmt(out, b);
                out.push(Ins::Jump(end));
                out.push(Ins::Label(t));
                self.expr_stmt(out, a);
                out.push(Ins::Label(end));
                // The expression's own (missing) value is popped too.
                out.push(Ins::Op(op::POP));
            }
            ExprKind::Assign(op, t, v) => self.assign(out, *op, t, v, false),
            ExprKind::Update { inc, target, .. } => self.update(out, *inc, true, target, false),
            ExprKind::Call(c, a) => {
                if self.call(out, c, a, false) {
                    out.push(Ins::Op(op::POP));
                }
            }
            _ => {
                self.expr(out, e);
                out.push(Ins::Op(op::POP));
            }
        }
    }

    fn constant(&self, e: &Expr) -> Option<Const> {
        match &e.kind {
            ExprKind::Num(n, _) => Some(Const::Num(*n)),
            ExprKind::Str(s) => Some(Const::Str(s.clone())),
            ExprKind::Ident(n) if n == "newline" => {
                // Measured on legacy 5.5 and in legacy 5.5 8 corpus.
                Some(Const::Str(
                    if self.cfg.rules.newline_cr {
                        "\r"
                    } else {
                        "\n"
                    }
                    .into(),
                ))
            }
            ExprKind::Member(o, p) => match &o.kind {
                ExprKind::Ident(c) if c == "Math" => MATH_CONSTS
                    .iter()
                    .find(|(n, _)| n == p)
                    .map(|(_, v)| Const::Num(*v)),
                ExprKind::Ident(c)
                    if c == "Number"
                        && matches!(
                            p.as_str(),
                            "MAX_VALUE"
                                | "MIN_VALUE"
                                | "NaN"
                                | "POSITIVE_INFINITY"
                                | "NEGATIVE_INFINITY"
                        ) =>
                {
                    Some(Const::Num(match p.as_str() {
                        "MAX_VALUE" => f64::MAX,
                        "MIN_VALUE" => 5e-324,
                        "POSITIVE_INFINITY" => f64::INFINITY,
                        "NEGATIVE_INFINITY" => f64::NEG_INFINITY,
                        _ => f64::NAN,
                    }))
                }
                ExprKind::Ident(c) if c == "Key" && !self.cfg.as1 => KEY_CONSTS
                    .iter()
                    .find(|(n, _)| n == p)
                    .map(|(_, v)| Const::Num(*v as f64)),
                _ => None,
            },
            ExprKind::Unary(UnOp::Not, x)
                if matches!(x.kind, ExprKind::Bool(_)) || self.constant(x).is_some() =>
            {
                None
            }
            ExprKind::Unary(UnOp::Neg, x) => match self.constant(x)? {
                Const::Num(n) => Some(Const::Num(-n)),
                _ => None,
            },
            ExprKind::Binary(op, a, b) => {
                // Inside a folded concatenation `newline` is "\r" (alone it is "\n").
                let nl = |e: &Expr| matches!(&e.kind, ExprKind::Ident(n) if n == "newline");
                let a = if nl(a) && matches!(op, BinOp::Add | BinOp::StrAdd) {
                    Const::Str("\r".into())
                } else {
                    self.constant(a)?
                };
                let b = if nl(b) && matches!(op, BinOp::Add | BinOp::StrAdd) {
                    Const::Str("\r".into())
                } else {
                    self.constant(b)?
                };
                match (op, a, b) {
                    (BinOp::Add, Const::Num(x), Const::Num(y)) => Some(Const::Num(x + y)),
                    (BinOp::Add, Const::Str(x), Const::Str(y)) => Some(Const::Str(x + &y)),
                    (BinOp::StrAdd, Const::Str(x), Const::Str(y)) => Some(Const::Str(x + &y)),
                    (BinOp::StrAdd, Const::Str(x), Const::Num(y)) => {
                        Some(Const::Str(x + &num_to_string(y)))
                    }
                    (BinOp::Sub, Const::Num(x), Const::Num(y)) => Some(Const::Num(x - y)),
                    (BinOp::Mul, Const::Num(x), Const::Num(y)) => Some(Const::Num(x * y)),
                    (BinOp::Div, Const::Num(x), Const::Num(y)) => Some(Const::Num(x / y)),
                    (BinOp::Mod, Const::Num(x), Const::Num(y)) => Some(Const::Num(x % y)),
                    (BinOp::BitAnd, Const::Num(x), Const::Num(y)) => {
                        Some(Const::Num((to_i32(x) & to_i32(y)) as f64))
                    }
                    (BinOp::BitOr, Const::Num(x), Const::Num(y)) => {
                        Some(Const::Num((to_i32(x) | to_i32(y)) as f64))
                    }
                    (BinOp::BitXor, Const::Num(x), Const::Num(y)) => {
                        Some(Const::Num((to_i32(x) ^ to_i32(y)) as f64))
                    }
                    (BinOp::Shl, Const::Num(x), Const::Num(y)) => Some(Const::Num(
                        to_i32(x).wrapping_shl(to_i32(y) as u32 & 31) as f64,
                    )),
                    (BinOp::Shr, Const::Num(x), Const::Num(y)) => {
                        Some(Const::Num((to_i32(x) >> (to_i32(y) as u32 & 31)) as f64))
                    }
                    (BinOp::UShr, Const::Num(x), Const::Num(y)) => Some(Const::Num(
                        ((to_i32(x) as u32) >> (to_i32(y) as u32 & 31)) as f64,
                    )),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The truth value of a constant (strings tested as numbers).
    fn const_truth(&self, e: &Expr) -> Option<bool> {
        if let ExprKind::Bool(b) = e.kind {
            return Some(b);
        }
        match self.constant(e)? {
            Const::Num(n) => Some(n != 0.0 && !n.is_nan()),
            Const::Str(s) => {
                let n = str_to_number(&s);
                Some(n != 0.0 && !n.is_nan())
            }
        }
    }

    /// A call of an action name (`gotoAndStop(...)`) that is the clip's method.
    fn is_member_action_call(&self, e: &Expr) -> bool {
        is_action_call(e)
            && matches!(&e.kind, ExprKind::Call(c, _) if matches!(&c.kind, ExprKind::Ident(n)
                if crate::check::action(n).is_some_and(|a| self.clip_method(a))))
    }

    /// Whether the action `name` is the clip's method here: in the instance methods of
    /// MovieClip's subclasses, and the functions in them.
    fn clip_method(&self, name: &str) -> bool {
        let env = self.cfg.env.as_ref();
        (env.and_then(|e| Some((e, e.class.as_ref()?))))
            .is_some_and(|(e, c)| crate::check::clip_method(e.classes, c, name))
            && !(self.fns.iter().rev())
                .find(|f| f.is_method)
                .is_some_and(|f| f.is_static)
    }

    fn push_const(&self, out: &mut Vec<Ins>, c: Const) {
        match c {
            Const::Num(n) => out.push(Ins::Push(vec![num_val(n)])),
            Const::Str(s) => out.push(Ins::Push(vec![Val::Str(s)])),
        }
    }

    pub fn expr(&mut self, out: &mut Vec<Ins>, e: &Expr) {
        if let Some(c) = self.constant(e) {
            self.push_const(out, c);
            return;
        }
        match &e.kind {
            ExprKind::Num(..) | ExprKind::Str(_) => unreachable!(),
            ExprKind::Bool(b) => out.push(Ins::Push(vec![Val::Bool(*b)])),
            ExprKind::Unary(UnOp::Not, x)
                if matches!(x.kind, ExprKind::Bool(_)) || self.constant(x).is_some() =>
            {
                // Folded; strings are tested as numbers, as legacy 5.5 does (`!'blah'` is true).
                let truthy = match (&x.kind, self.constant(x)) {
                    (ExprKind::Bool(b), _) => *b,
                    (_, Some(Const::Num(n))) => n != 0.0 && !n.is_nan(),
                    (_, Some(Const::Str(s))) => {
                        let n = str_to_number(&s);
                        n != 0.0 && !n.is_nan()
                    }
                    _ => false,
                };
                out.push(Ins::Push(vec![Val::Bool(!truthy)]));
            }
            ExprKind::Null => out.push(Ins::Push(vec![Val::Null])),
            ExprKind::Undefined => out.push(Ins::Push(vec![Val::Undef])),
            ExprKind::This => self.name(out, "this"),
            ExprKind::Super => self.name(out, "super"),
            ExprKind::Ident(n) => {
                if let Some((owner, m)) = self.member_of_class(n) {
                    if let (MemberKind2::Property { get: true, .. }, true) =
                        (m.kind, self.direct_getters)
                    {
                        out.push(Ins::Push(vec![Val::Double(0.0)]));
                        self.member_owner(out, &owner, &m);
                        out.push(Ins::Push(vec![Val::Str(format!("__get__{n}"))]));
                        out.push(Ins::Op(op::CALL_METHOD));
                    } else {
                        self.member_owner(out, &owner, &m);
                        out.push(Ins::Push(vec![Val::Str(n.clone())]));
                        out.push(Ins::Op(op::GET_MEMBER));
                    }
                    return;
                }
                if let Some(full) = self.class_named(n) {
                    self.qualified(out, &full);
                    return;
                }
                if self.reg_of(n).is_none()
                    && !self.is_declared_local(n)
                    && let Some(i) = self.prop(n)
                {
                    out.push(Ins::Push(vec![Val::Str(String::new()), num_val(i as f64)]));
                    out.push(Ins::Op(op::GET_PROPERTY));
                    return;
                }
                self.name(out, n);
            }
            ExprKind::Path(p) => {
                out.push(Ins::Push(vec![Val::Str(p.clone())]));
                out.push(Ins::Op(op::GET_VARIABLE));
            }
            ExprKind::Array(v) => {
                for x in v.iter().rev() {
                    self.expr(out, x);
                }
                out.push(Ins::Push(vec![count_val(v.len())]));
                out.push(Ins::Op(op::INIT_ARRAY));
            }
            ExprKind::Object(v) => {
                for (k, x) in v {
                    out.push(Ins::Push(vec![Val::Str(k.clone())]));
                    self.expr(out, x);
                }
                out.push(Ins::Push(vec![count_val(v.len())]));
                out.push(Ins::Op(op::INIT_OBJECT));
            }
            ExprKind::Function(f) => self.function(out, f),
            ExprKind::Member(..) if self.cfg.version < 5 && swf4_path(e).is_some() => {
                out.push(Ins::Push(vec![Val::Str(swf4_path(e).unwrap())]));
                out.push(Ins::Op(op::GET_VARIABLE));
            }
            ExprKind::Member(o, p) => {
                if let Some(c) = self.class_ref(e) {
                    self.qualified(out, &c);
                    return;
                }
                if let (Some((true, _)), true) = (self.property_of(o, p), self.direct_getters) {
                    out.push(Ins::Push(vec![Val::Double(0.0)]));
                    self.expr(out, o);
                    out.push(Ins::Push(vec![Val::Str(format!("__get__{p}"))]));
                    out.push(Ins::Op(op::CALL_METHOD));
                    return;
                }
                self.member_object(out, o, p);
                out.push(Ins::Push(vec![Val::Str(p.clone())]));
                out.push(Ins::Op(op::GET_MEMBER));
            }
            ExprKind::Index(o, i) => {
                self.expr(out, o);
                self.expr(out, i);
                out.push(Ins::Op(op::GET_MEMBER));
            }
            ExprKind::Call(c, a) => {
                if !self.call(out, c, a, true) {
                    // A built-in action with no result used as a value: legacy 5.5 pushes
                    // `undefined` twice (seen with `var mc = duplicateMovieClip(...)`).
                    out.push(Ins::Push(vec![Val::Undef, Val::Undef]));
                }
            }
            ExprKind::New(c, a) => {
                for x in a.iter().rev() {
                    self.expr(out, x);
                }
                out.push(Ins::Push(vec![count_val(a.len())]));
                match &c.kind {
                    ExprKind::Ident(n) if self.class_named(n).is_some_and(|f| f.contains('.')) => {
                        let full = self.class_named(n).unwrap();
                        let (pkg, cls) = full.rsplit_once('.').unwrap();
                        self.qualified(out, pkg);
                        out.push(Ins::Push(vec![Val::Str(cls.to_string())]));
                        out.push(Ins::Op(op::NEW_METHOD));
                    }
                    // A constructor in a register: the register, `undefined` and NewMethod (legacy
                    // 5.5's mx.data.formatters.Custom, `new cls()`).
                    ExprKind::Ident(n) if self.reg_of(n).is_some() => {
                        let r = self.reg_of(n).unwrap();
                        out.push(Ins::Push(vec![Val::Reg(r), Val::Undef]));
                        out.push(Ins::Op(op::NEW_METHOD));
                    }
                    ExprKind::Ident(n) => {
                        out.push(Ins::Push(vec![Val::Str(n.clone())]));
                        out.push(Ins::Op(op::NEW_OBJECT));
                    }
                    ExprKind::Member(o, p) => {
                        self.expr(out, o);
                        out.push(Ins::Push(vec![Val::Str(p.clone())]));
                        out.push(Ins::Op(op::NEW_METHOD));
                    }
                    ExprKind::Index(o, i) => {
                        self.expr(out, o);
                        self.expr(out, i);
                        out.push(Ins::Op(op::NEW_METHOD));
                    }
                    _ => {
                        self.expr(out, c);
                        out.push(Ins::Push(vec![Val::Undef]));
                        out.push(Ins::Op(op::NEW_METHOD));
                    }
                }
            }
            ExprKind::Unary(u, x) => match u {
                UnOp::Neg => {
                    out.push(Ins::Push(vec![Val::Double(0.0)]));
                    self.expr(out, x);
                    out.push(Ins::Op(op::SUBTRACT));
                }
                UnOp::Plus => self.expr(out, x),
                UnOp::Not => {
                    self.expr(out, x);
                    out.push(Ins::Op(op::NOT));
                }
                UnOp::BitNot => {
                    self.expr(out, x);
                    out.push(Ins::Push(vec![Val::Double(4294967295.0)]));
                    out.push(Ins::Op(op::BIT_XOR));
                }
                UnOp::TypeOf => {
                    self.expr(out, x);
                    out.push(Ins::Op(op::TYPE_OF));
                }
                UnOp::Void => {
                    self.expr(out, x);
                    out.push(Ins::Op(op::POP));
                    out.push(Ins::Push(vec![Val::Undef]));
                }
            },
            ExprKind::Delete(x) => self.delete(out, x),
            ExprKind::Update {
                inc,
                prefix,
                target,
            } => {
                if *prefix {
                    self.update(out, *inc, true, target, true);
                } else {
                    // The old value, then the update as a statement.
                    self.expr(out, target);
                    self.update(out, *inc, false, target, false);
                }
            }
            ExprKind::Binary(o @ (BinOp::OldAnd | BinOp::OldOr), a, b)
                if self.const_truth(a).is_some() && self.const_truth(b).is_some() =>
            {
                let (x, y) = (self.const_truth(a).unwrap(), self.const_truth(b).unwrap());
                out.push(Ins::Push(vec![Val::Bool(if *o == BinOp::OldAnd {
                    x && y
                } else {
                    x || y
                })]));
            }
            ExprKind::Binary(op, a, b) => self.binary(out, *op, a, b),
            ExprKind::Logical(l, a, b) => {
                let end = self.label();
                self.expr(out, a);
                out.push(Ins::Op(op::PUSH_DUPLICATE));
                if *l == LogicOp::And {
                    out.push(Ins::Op(op::NOT));
                }
                out.push(Ins::If(end));
                out.push(Ins::Op(op::POP));
                self.expr(out, b);
                out.push(Ins::Label(end));
            }
            ExprKind::Cond(c, a, b) => {
                let t = self.label();
                let end = self.label();
                self.expr(out, c);
                out.push(Ins::If(t));
                self.expr(out, b);
                out.push(Ins::Jump(end));
                out.push(Ins::Label(t));
                self.expr(out, a);
                out.push(Ins::Label(end));
            }
            ExprKind::Assign(op, t, v) => self.assign(out, *op, t, v, true),
            ExprKind::Seq(v) => {
                for (k, x) in v.iter().enumerate() {
                    if k + 1 < v.len() {
                        self.expr_stmt(out, x);
                    } else {
                        self.expr(out, x);
                    }
                }
            }
        }
    }

    fn is_declared_local(&self, n: &str) -> bool {
        let f = self.fns.last().unwrap();
        f.info.as_ref().is_some_and(|i| i.locals.contains(n)) || f.params.contains(n)
    }

    /// A local, parameter or register variable of the current function.
    fn is_local(&self, n: &str) -> bool {
        self.reg_of(n).is_some() && !crate::scope::PRELOADS.contains(&n)
            || self.is_declared_local(n)
    }

    /// A member of the class being compiled (or its superclasses) that an unqualified name
    /// refers to.
    fn member_of_class(&self, n: &str) -> Option<(String, MemberInfo)> {
        if self.is_local(n) {
            return None;
        }
        let env = self.cfg.env.as_ref()?;
        let class = env.class.as_ref()?;
        let (c, m) = env.classes.find_member(class, n)?;
        Some((c.name.clone(), m.clone()))
    }

    /// The class an unqualified name refers to, if it names one.
    fn class_named(&self, n: &str) -> Option<String> {
        if self.is_local(n) || self.member_of_class(n).is_some() {
            return None;
        }
        if self
            .fns
            .iter()
            .any(|f| f.info.is_none() && f.types.contains_key(n))
        {
            return None;
        }
        let env = self.cfg.env.as_ref()?;
        env.classes.resolve_loaded(n, &env.scope)
    }

    /// Pushes the object of `o.p`. A class's static member it inherits goes through the class that
    /// declares it: `mx.data.binding.DataType.findString(…)` calls
    /// `mx.data.binding.DataAccessor.findString` (legacy 5.5, its DataType class).
    fn member_object(&mut self, out: &mut Vec<Ins>, o: &Expr, p: &str) {
        if let Some(c) = self.class_ref(o)
            && let Some(env) = self.cfg.env.as_ref()
            && let Some((owner, m)) = env.classes.find_member(&c, p)
            && m.is_static
            && !owner.intrinsic
            && owner.name != c
        {
            let owner = owner.name.clone();
            self.qualified(out, &owner);
            return;
        }
        self.expr(out, o);
    }

    /// The class an expression names (`Foo`, `a.b.Foo`), for static member access.
    fn class_ref(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Ident(n) => self.class_named(n),
            ExprKind::Member(..) => {
                let d = dotted(e)?;
                let first = d.split('.').next()?;
                if self.is_local(first) || self.member_of_class(first).is_some() {
                    return None;
                }
                let env = self.cfg.env.as_ref()?;
                env.classes.get(&d).map(|c| c.name.clone())
            }
            _ => None,
        }
    }

    /// The static type of an expression, when known.
    fn type_of(&self, e: &Expr) -> Option<String> {
        let env = self.cfg.env.as_ref()?;
        match &e.kind {
            ExprKind::Str(_) => Some("String".into()),
            ExprKind::Num(..) => Some("Number".into()),
            ExprKind::Bool(_) => Some("Boolean".into()),
            ExprKind::Array(_) => Some("Array".into()),
            ExprKind::This => {
                let f = self.fns.last().unwrap();
                if f.is_static || !f.is_method {
                    None
                } else {
                    env.class.clone()
                }
            }
            ExprKind::Super => {
                let c = env.class.as_ref()?;
                env.classes.get(c)?.superclass.clone()
            }
            ExprKind::Ident(n) => {
                for f in self.fns.iter().rev() {
                    if let Some(t) = f.types.get(n) {
                        return t.clone();
                    }
                    if f.info.is_some()
                        && (f.params.contains(n) || f.info.as_ref().unwrap().locals.contains(n))
                    {
                        return None;
                    }
                }
                let (_, m) = self.member_of_class(n)?;
                if m.kind == MemberKind2::Method {
                    None
                } else {
                    m.ty
                }
            }
            ExprKind::Member(o, p) => {
                if let Some(c) = self.class_ref(o) {
                    let (_, m) = env.classes.find_member(&c, p)?;
                    return if m.kind == MemberKind2::Method {
                        None
                    } else {
                        m.ty.clone()
                    };
                }
                let t = self.type_of(o)?;
                let (_, m) = env.classes.find_member(&t, p)?;
                if m.kind == MemberKind2::Method {
                    None
                } else {
                    m.ty.clone()
                }
            }
            ExprKind::Call(c, _) => match &c.kind {
                ExprKind::Member(o, p) => {
                    let t = self.class_ref(o).or_else(|| self.type_of(o))?;
                    let (_, m) = env.classes.find_member(&t, p)?;
                    if m.kind == MemberKind2::Method {
                        m.ty.clone()
                    } else {
                        None
                    }
                }
                ExprKind::Ident(n) => {
                    if let Some(c) = self.class_named(n) {
                        return Some(c);
                    }
                    let (_, m) = self.member_of_class(n)?;
                    if m.kind == MemberKind2::Method {
                        m.ty
                    } else {
                        None
                    }
                }
                _ => None,
            },
            ExprKind::New(c, _) => self.class_ref(c),
            _ => None,
        }
    }

    /// The property kind of `o.p` when `o`'s type has a getter/setter `p`:
    /// (getter, setter, is_static).
    fn property_of(&self, o: &Expr, p: &str) -> Option<(bool, bool)> {
        let env = self.cfg.env.as_ref()?;
        let (t, want_static) = match self.class_ref(o) {
            Some(c) => (c, true),
            None => (self.type_of(o)?, false),
        };
        let (owner, m) = env.classes.find_member(&t, p)?;
        // Experiment: for intrinsic declarations, only the type's own properties.
        if self.cfg.rules.own_props_intrinsic && owner.intrinsic && owner.name != t {
            return None;
        }
        match m.kind {
            MemberKind2::Property { get, set } if m.is_static == want_static => Some((get, set)),
            _ => None,
        }
    }

    fn this_expr(&mut self, out: &mut Vec<Ins>) {
        self.name(out, "this");
    }

    /// Pushes the object an unqualified member name belongs to: `this`, or the owner class.
    fn member_owner(&mut self, out: &mut Vec<Ins>, owner: &str, m: &MemberInfo) {
        if m.is_static {
            self.qualified(out, owner);
        } else if self.cur().proto_init {
            self.qualified(out, owner);
            out.push(Ins::Push(vec![Val::Str("prototype".into())]));
            out.push(Ins::Op(op::GET_MEMBER));
        } else {
            self.this_expr(out);
        }
    }

    fn name(&mut self, out: &mut Vec<Ins>, n: &str) {
        match self.reg_of(n) {
            Some(r) => out.push(Ins::Push(vec![Val::Reg(r)])),
            None => {
                out.push(Ins::Push(vec![Val::Str(n.to_string())]));
                out.push(Ins::Op(op::GET_VARIABLE));
            }
        }
    }

    fn binary(&mut self, out: &mut Vec<Ins>, o: BinOp, a: &Expr, b: &Expr) {
        // Before SWF 6 there is no Greater: `a > b` is `b < a`, `a <= b` is `!(b < a)`.
        if self.cfg.version < 6 && matches!(o, BinOp::Gt | BinOp::Le) {
            self.expr(out, b);
            self.expr(out, a);
            out.push(Ins::Op(if self.cfg.version < 5 {
                op::LESS
            } else {
                op::LESS2
            }));
            if o == BinOp::Le {
                out.push(Ins::Op(op::NOT));
            }
            return;
        }
        self.expr(out, a);
        self.expr(out, b);
        self.binary_op(out, o);
    }

    fn binary_op(&mut self, out: &mut Vec<Ins>, o: BinOp) {
        let (code, not) = match o {
            BinOp::Add => (op::ADD2, false),
            BinOp::Sub => (op::SUBTRACT, false),
            BinOp::Mul => (op::MULTIPLY, false),
            BinOp::Div => (op::DIVIDE, false),
            BinOp::Mod => (op::MODULO, false),
            BinOp::Shl => (op::BIT_LSHIFT, false),
            BinOp::Shr => (op::BIT_RSHIFT, false),
            BinOp::UShr => (op::BIT_URSHIFT, false),
            BinOp::BitAnd => (op::BIT_AND, false),
            BinOp::BitOr => (op::BIT_OR, false),
            BinOp::BitXor => (op::BIT_XOR, false),
            BinOp::Eq => (op::EQUALS2, false),
            BinOp::Ne => (op::EQUALS2, true),
            BinOp::StrictEq => (op::STRICT_EQUALS, false),
            BinOp::StrictNe => (op::STRICT_EQUALS, true),
            BinOp::Lt => (op::LESS2, false),
            BinOp::Gt => (op::GREATER, false),
            BinOp::Le => (op::GREATER, true),
            BinOp::Ge => (op::LESS2, true),
            BinOp::InstanceOf => (op::INSTANCE_OF, false),
            BinOp::StrEq => (op::STRING_EQUALS, false),
            BinOp::StrNe => (op::STRING_EQUALS, true),
            BinOp::StrLt => (op::STRING_LESS, false),
            BinOp::StrGt => (op::STRING_GREATER, false),
            BinOp::StrLe => (op::STRING_GREATER, true),
            BinOp::StrGe => (op::STRING_LESS, true),
            BinOp::StrAdd => (op::STRING_ADD, false),
            BinOp::OldAnd => (op::AND, false),
            BinOp::OldOr => (op::OR, false),
        };
        let v = self.cfg.version;
        let code = match code {
            // SWF 4: the SWF 4 actions.
            op::ADD2 if v < 5 => op::ADD,
            op::EQUALS2 if v < 5 => op::EQUALS,
            op::LESS2 if v < 5 => op::LESS,
            // SWF 5: no strict equality.
            op::STRICT_EQUALS if v < 6 => {
                if v < 5 {
                    op::EQUALS
                } else {
                    op::EQUALS2
                }
            }
            c => c,
        };
        out.push(Ins::Op(code));
        if not {
            out.push(Ins::Op(op::NOT));
        }
    }

    fn delete(&mut self, out: &mut Vec<Ins>, x: &Expr) {
        match &x.kind {
            // A variable kept in a register can't be deleted.
            ExprKind::Ident(n) if self.reg_of(n).is_some() => {
                out.push(Ins::Push(vec![Val::Bool(false)]))
            }
            ExprKind::Ident(n) if self.member_of_class(n).is_some() => {
                let (owner, m) = self.member_of_class(n).unwrap();
                self.member_owner(out, &owner, &m);
                out.push(Ins::Push(vec![Val::Str(n.clone())]));
                out.push(Ins::Op(op::DELETE));
            }
            ExprKind::Ident(n) => {
                out.push(Ins::Push(vec![Val::Str(n.clone())]));
                out.push(Ins::Op(op::DELETE2));
            }
            ExprKind::Member(o, p) => {
                self.expr(out, o);
                out.push(Ins::Push(vec![Val::Str(p.clone())]));
                out.push(Ins::Op(op::DELETE));
            }
            ExprKind::Index(o, i) => {
                self.expr(out, o);
                self.expr(out, i);
                out.push(Ins::Op(op::DELETE));
            }
            _ => {
                self.expr(out, x);
                out.push(Ins::Op(op::DELETE2));
            }
        }
    }

    /// Assignment and compound assignment.
    fn assign(&mut self, out: &mut Vec<Ins>, o: Option<BinOp>, t: &Expr, v: &Expr, want: bool) {
        match o {
            None => {
                // A property read that is itself the assigned value is read plainly.
                let plain = self.cfg.rules.rhs_plain
                    && matches!(v.kind, ExprKind::Member(..) | ExprKind::Ident(_))
                    && !v.paren;
                let mut value = |g: &mut Gen, out: &mut Vec<Ins>| {
                    if plain {
                        g.expr_plain(out, v);
                    } else {
                        g.expr(out, v);
                    }
                };
                self.assign_from(out, t, &mut value, want);
            }
            Some(bop) => {
                // Compound assignments read and write properties plainly, on both sides.
                let saved = (self.direct_setters, self.direct_getters);
                self.direct_setters = false;
                let v_plain = self.cfg.rules.rhs_plain
                    && matches!(v.kind, ExprKind::Member(..) | ExprKind::Ident(_))
                    && !v.paren;
                let mut value = |g: &mut Gen, out: &mut Vec<Ins>| {
                    g.expr_plain(out, t);
                    if v_plain {
                        g.expr_plain(out, v);
                    } else {
                        g.expr(out, v);
                    }
                    g.binary_op(out, bop);
                };
                self.assign_from(out, t, &mut value, want);
                (self.direct_setters, self.direct_getters) = saved;
            }
        }
    }

    /// Stores the value produced by `value` in the target `t`, leaving it on the stack when
    /// `want` is set.
    fn assign_from(
        &mut self,
        out: &mut Vec<Ins>,
        t: &Expr,
        value: &mut dyn FnMut(&mut Gen, &mut Vec<Ins>),
        want: bool,
    ) {
        match &t.kind {
            ExprKind::Ident(n) if self.member_of_class(n).is_some() => {
                let (owner, m) = self.member_of_class(n).unwrap();
                if let (MemberKind2::Property { set: true, .. }, true) =
                    (m.kind, self.direct_setters)
                {
                    value(self, out);
                    out.push(Ins::Push(vec![Val::Int(1)]));
                    self.member_owner(out, &owner, &m);
                    out.push(Ins::Push(vec![Val::Str(format!("__set__{n}"))]));
                    out.push(Ins::Op(op::CALL_METHOD));
                    if !want {
                        out.push(Ins::Op(op::POP));
                    }
                    return;
                }
                self.member_owner(out, &owner, &m);
                out.push(Ins::Push(vec![Val::Str(n.clone())]));
                value(self, out);
                self.store_tail(out, op::SET_MEMBER, want);
            }
            ExprKind::Ident(n) => {
                if let Some(r) = self.reg_of(n) {
                    value(self, out);
                    out.push(Ins::Act(op::STORE_REGISTER, vec![r]));
                    if !want {
                        out.push(Ins::Op(op::POP));
                    }
                    return;
                }
                if !self.is_declared_local(n)
                    && let Some(i) = self.prop(n)
                {
                    out.push(Ins::Push(vec![Val::Str(String::new()), num_val(i as f64)]));
                    value(self, out);
                    self.store_tail(out, op::SET_PROPERTY, want);
                    return;
                }
                out.push(Ins::Push(vec![Val::Str(n.clone())]));
                value(self, out);
                self.store_tail(out, op::SET_VARIABLE, want);
            }
            ExprKind::This | ExprKind::Super => {
                let n = if matches!(t.kind, ExprKind::This) {
                    "this"
                } else {
                    "super"
                };
                out.push(Ins::Push(vec![Val::Str(n.into())]));
                value(self, out);
                self.store_tail(out, op::SET_VARIABLE, want);
            }
            ExprKind::Path(p) => {
                out.push(Ins::Push(vec![Val::Str(p.clone())]));
                value(self, out);
                self.store_tail(out, op::SET_VARIABLE, want);
            }
            ExprKind::Member(..) if self.cfg.version < 5 && swf4_path(t).is_some() => {
                out.push(Ins::Push(vec![Val::Str(swf4_path(t).unwrap())]));
                value(self, out);
                self.store_tail(out, op::SET_VARIABLE, want);
            }
            ExprKind::Member(o, p) => {
                if self.direct_setters
                    && let Some((_, true)) = self.property_of(o, p)
                {
                    value(self, out);
                    out.push(Ins::Push(vec![Val::Int(1)]));
                    self.expr(out, o);
                    out.push(Ins::Push(vec![Val::Str(format!("__set__{p}"))]));
                    out.push(Ins::Op(op::CALL_METHOD));
                    if !want {
                        out.push(Ins::Op(op::POP));
                    }
                    return;
                }
                self.expr(out, o);
                out.push(Ins::Push(vec![Val::Str(p.clone())]));
                value(self, out);
                self.store_tail(out, op::SET_MEMBER, want);
            }
            ExprKind::Index(o, i) => {
                self.expr(out, o);
                self.expr(out, i);
                value(self, out);
                self.store_tail(out, op::SET_MEMBER, want);
            }
            _ => {
                // Not assignable: evaluate for effect.
                self.error(
                    Code::Syntax,
                    "Left side of assignment operator must be variable or property.",
                    t.pos,
                );
                value(self, out);
                if !want {
                    out.push(Ins::Op(op::POP));
                }
            }
        }
    }

    /// Reads an assignment target with its last property read plainly (no getter call), as
    /// compound assignments do.
    fn expr_plain(&mut self, out: &mut Vec<Ins>, t: &Expr) {
        if let Some(c) = self.constant(t) {
            self.push_const(out, c);
            return;
        }
        let saved = self.direct_getters;
        match &t.kind {
            ExprKind::Member(..) if self.cfg.version < 5 && swf4_path(t).is_some() => {
                self.expr(out, t)
            }
            ExprKind::Member(o, p) => {
                self.expr(out, o);
                out.push(Ins::Push(vec![Val::Str(p.clone())]));
                out.push(Ins::Op(op::GET_MEMBER));
            }
            _ => {
                self.direct_getters = false;
                self.expr(out, t);
            }
        }
        self.direct_getters = saved;
    }

    fn store_tail(&mut self, out: &mut Vec<Ins>, code: u8, want: bool) {
        if want {
            out.push(Ins::Act(op::STORE_REGISTER, vec![0]));
            out.push(Ins::Op(code));
            out.push(Ins::Push(vec![Val::Reg(0)]));
        } else {
            out.push(Ins::Op(code));
        }
    }

    fn update(&mut self, out: &mut Vec<Ins>, inc: bool, _prefix: bool, t: &Expr, want: bool) {
        let code = if inc { op::INCREMENT } else { op::DECREMENT };
        let saved = (self.direct_setters, self.direct_getters);
        self.direct_setters = false;
        let mut value = |g: &mut Gen, out: &mut Vec<Ins>| {
            g.expr_plain(out, t);
            out.push(Ins::Op(code));
        };
        self.assign_from(out, t, &mut value, want);
        (self.direct_setters, self.direct_getters) = saved;
    }

    // ---- calls and built-in functions ----

    /// Compiles a call. Returns whether a value was pushed.
    fn call(&mut self, out: &mut Vec<Ins>, c: &Expr, a: &[Expr], want: bool) -> bool {
        // SWF 4 has no Math object: Math.random() is random(2147483647) / 2147483647.
        if self.cfg.version < 5 && a.is_empty() && dotted(c).as_deref() == Some("Math.random") {
            out.push(Ins::Push(vec![Val::Int(2147483647)]));
            out.push(Ins::Op(op::RANDOM_NUMBER));
            out.push(Ins::Push(vec![Val::Int(2147483647)]));
            out.push(Ins::Op(op::DIVIDE));
            return true;
        }
        // A cast to a class: `Type(value)`.
        if a.len() == 1
            && self.cfg.version >= 7
            && !c.paren
            && let Some(cls) = self.class_ref(c)
            && !matches!(
                cls.as_str(),
                "Boolean"
                    | "Number"
                    | "String"
                    | "Array"
                    | "Object"
                    | "Function"
                    | "Date"
                    | "Error"
            )
        {
            self.qualified(out, &cls);
            self.expr(out, &a[0]);
            out.push(Ins::Op(op::CAST_OP));
            return true;
        }
        let mut method = None;
        if let (ExprKind::Ident(n), false) = (&c.kind, c.paren) {
            if let Some(name) = crate::check::action(n) {
                if self.clip_method(name) {
                    method = Some(name);
                } else if let Some(pushed) = self.builtin(out, name, a, want, c.pos) {
                    return pushed;
                }
            } else if !self.script_functions.contains(n)
                && !self.is_local(n)
                && self.member_of_class(n).is_none()
                && let Some(pushed) = self.builtin(out, n, a, want, c.pos)
            {
                return pushed;
            }
        }
        for x in a.iter().rev() {
            self.expr(out, x);
        }
        out.push(Ins::Push(vec![count_val(a.len())]));
        match &c.kind {
            ExprKind::Ident(n) if method.is_some() => {
                // (In a `with` it is whoever's has the name as written.)
                if self.with_depth > 0 {
                    out.push(Ins::Push(vec![Val::Str(n.clone())]));
                    out.push(Ins::Op(op::CALL_FUNCTION));
                } else {
                    self.this_expr(out);
                    out.push(Ins::Push(vec![Val::Str(method.unwrap_or(n).to_owned())]));
                    out.push(Ins::Op(op::CALL_METHOD));
                }
            }
            ExprKind::Ident(n) if self.member_of_class(n).is_some() => {
                let (owner, m) = self.member_of_class(n).unwrap();
                self.member_owner(out, &owner, &m);
                out.push(Ins::Push(vec![Val::Str(n.clone())]));
                out.push(Ins::Op(op::CALL_METHOD));
            }
            ExprKind::Ident(n) if self.class_named(n).is_some_and(|f| f.contains('.')) => {
                let full = self.class_named(n).unwrap();
                let (pkg, cls) = full.rsplit_once('.').unwrap();
                self.qualified(out, pkg);
                out.push(Ins::Push(vec![Val::Str(cls.to_string())]));
                out.push(Ins::Op(op::CALL_METHOD));
            }
            ExprKind::Super if !self.cfg.debug => {
                // super(...): call the superclass constructor on this object.
                self.name(out, "super");
                out.push(Ins::Push(vec![Val::Undef]));
                out.push(Ins::Op(op::CALL_METHOD));
            }
            ExprKind::Super => {
                // Without registers (Permit debugging), legacy 5.5 calls it by name (d2_debug's
                // Foo).
                out.push(Ins::Push(vec![Val::Str("super".into())]));
                out.push(Ins::Op(op::CALL_FUNCTION));
            }
            ExprKind::Ident(n) if self.reg_of(n).is_none() => {
                out.push(Ins::Push(vec![Val::Str(n.clone())]));
                out.push(Ins::Op(op::CALL_FUNCTION));
            }
            ExprKind::Member(o, p) => {
                self.member_object(out, o, p);
                out.push(Ins::Push(vec![Val::Str(p.clone())]));
                out.push(Ins::Op(op::CALL_METHOD));
            }
            ExprKind::Index(o, i) => {
                self.expr(out, o);
                self.expr(out, i);
                out.push(Ins::Op(op::CALL_METHOD));
            }
            ExprKind::Array(_) | ExprKind::Str(_) | ExprKind::Object(_) | ExprKind::Num(..) => {
                // A literal callee: its value names the function.
                self.expr(out, c);
                out.push(Ins::Op(op::CALL_FUNCTION));
            }
            _ => {
                self.expr(out, c);
                out.push(Ins::Push(vec![Val::Undef]));
                out.push(Ins::Op(op::CALL_METHOD));
            }
        }
        true
    }

    fn arg_str(a: &[Expr], i: usize) -> Option<&str> {
        match a.get(i).map(|e| &e.kind) {
            Some(ExprKind::Str(s)) => Some(s),
            _ => None,
        }
    }

    /// Global functions that compile to their own actions. Returns `None` when `name` is not
    /// one (or the arguments don't fit), else whether a value was pushed.
    fn builtin(
        &mut self,
        out: &mut Vec<Ins>,
        name: &str,
        a: &[Expr],
        want: bool,
        pos: Pos,
    ) -> Option<bool> {
        let v = self.cfg.version;
        let simple = |out: &mut Vec<Ins>, code: u8| out.push(Ins::Op(code));
        match (name, a.len()) {
            ("play", 0) => simple(out, op::PLAY),
            ("stop", 0) => simple(out, op::STOP),
            ("nextFrame", 0) => simple(out, op::NEXT_FRAME),
            ("prevFrame", 0) => simple(out, op::PREV_FRAME),
            ("toggleHighQuality", 0) => simple(out, op::TOGGLE_QUALITY),
            ("stopAllSounds", 0) => simple(out, op::STOP_SOUNDS),
            ("stopDrag", 0) => simple(out, op::END_DRAG),
            ("gotoAndPlay" | "gotoAndStop", 1 | 2) => {
                let play = name == "gotoAndPlay";
                let (scene, frame) = if a.len() == 2 {
                    (Some(&a[0]), &a[1])
                } else {
                    (None, &a[0])
                };
                let base = match scene {
                    Some(Expr {
                        kind: ExprKind::Str(s),
                        pos,
                        ..
                    }) => self.scene_start(s, *pos),
                    Some(_) => None,
                    None => None,
                };
                match &frame.kind {
                    ExprKind::Num(n, _)
                        if *n >= 1.0 && scene.is_none()
                            || matches!(frame.kind, ExprKind::Num(..)) && base.is_some()
                            || matches!(frame.kind, ExprKind::Num(..)) && scene.is_some() =>
                    {
                        let ExprKind::Num(n, _) = &frame.kind else {
                            unreachable!()
                        };
                        let f = (*n as i64 - 1 + base.unwrap_or(0) as i64).clamp(0, 65535) as u16;
                        out.push(Ins::Act(op::GOTO_FRAME, f.to_le_bytes().to_vec()));
                    }
                    ExprKind::Str(l)
                        if scene.is_none() && !l.contains(':') && !l.starts_with('/') =>
                    {
                        out.push(Ins::Act(op::GOTO_LABEL, cstr(l, v)));
                    }
                    _ => {
                        self.expr(out, frame);
                        let flags = play as u8;
                        match base {
                            Some(b) if b > 0 => {
                                let mut body = vec![flags | 2];
                                body.extend_from_slice(&(b as u16).to_le_bytes());
                                out.push(Ins::Act(op::GOTO_FRAME2, body));
                            }
                            _ => out.push(Ins::Act(op::GOTO_FRAME2, vec![flags])),
                        }
                        return Some(false);
                    }
                }
                if play {
                    out.push(Ins::Op(op::PLAY));
                }
            }
            ("nextScene" | "prevScene", 0) => {
                let unit = self.cfg.unit.clone();
                let f = self.cfg.scenes.and_then(|r| {
                    if name == "nextScene" {
                        r.next_scene(&unit)
                    } else {
                        r.prev_scene(&unit)
                    }
                });
                let Some(f) = f else {
                    self.error(
                        Code::Semantic,
                        format!("{name}() : there is no such scene"),
                        pos,
                    );
                    return Some(false);
                };
                out.push(Ins::Act(op::GOTO_FRAME, (f as u16).to_le_bytes().to_vec()));
                out.push(Ins::Op(op::PLAY));
            }
            ("getURL", 1..=3) => {
                let method = match a.get(2).map(|e| &e.kind) {
                    None => 0,
                    Some(ExprKind::Str(m)) if m.eq_ignore_ascii_case("GET") => 1,
                    Some(ExprKind::Str(m)) if m.eq_ignore_ascii_case("POST") => 2,
                    Some(_) => 0,
                };
                let url = Self::arg_str(a, 0);
                let target = if a.len() >= 2 {
                    Self::arg_str(a, 1)
                } else {
                    Some("")
                };
                if let (Some(u), Some(t), true) = (url, target, a.len() < 3) {
                    let mut b = cstr(u, v);
                    b.extend(cstr(t, v));
                    out.push(Ins::Act(op::GET_URL, b));
                } else {
                    self.expr(out, &a[0]);
                    match a.get(1) {
                        Some(t) => self.expr(out, t),
                        None => out.push(Ins::Push(vec![Val::Str(String::new())])),
                    }
                    out.push(Ins::Act(op::GET_URL2, vec![method]));
                }
            }
            ("loadMovie" | "loadVariables", 2..=3) => {
                let method = Self::method_flag(a.get(2));
                let vars = name == "loadVariables";
                self.expr(out, &a[0]);
                self.expr(out, &a[1]);
                out.push(Ins::Act(
                    op::GET_URL2,
                    vec![method | 0x40 | if vars { 0x80 } else { 0 }],
                ));
            }
            ("loadMovieNum" | "loadVariablesNum", 2..=3) => {
                let method = Self::method_flag(a.get(2));
                let vars = name == "loadVariablesNum";
                let level = match &a[1].kind {
                    ExprKind::Num(n, _) => Some(format!("_level{}", *n as i64)),
                    _ => None,
                };
                match (Self::arg_str(a, 0), level) {
                    (Some(u), Some(l)) if method == 0 && !vars => {
                        let mut b = cstr(u, v);
                        b.extend(cstr(&l, v));
                        out.push(Ins::Act(op::GET_URL, b));
                    }
                    (_, level) => {
                        self.expr(out, &a[0]);
                        match level {
                            Some(l) => out.push(Ins::Push(vec![Val::Str(l)])),
                            None => {
                                out.push(Ins::Push(vec![Val::Str("_level".into())]));
                                self.expr(out, &a[1]);
                                out.push(Ins::Op(op::STRING_ADD));
                            }
                        }
                        out.push(Ins::Act(
                            op::GET_URL2,
                            vec![method | if vars { 0x80 } else { 0 }],
                        ));
                    }
                }
            }
            ("unloadMovie", 1) => {
                out.push(Ins::Push(vec![Val::Str(String::new())]));
                self.expr(out, &a[0]);
                out.push(Ins::Act(op::GET_URL2, vec![0x40]));
            }
            ("unloadMovieNum", 1) => match &a[0].kind {
                ExprKind::Num(n, _) => {
                    let mut b = cstr("", v);
                    b.extend(cstr(&format!("_level{}", *n as i64), v));
                    out.push(Ins::Act(op::GET_URL, b));
                }
                _ => {
                    out.push(Ins::Push(vec![
                        Val::Str(String::new()),
                        Val::Str("_level".into()),
                    ]));
                    self.expr(out, &a[0]);
                    out.push(Ins::Op(op::STRING_ADD));
                    out.push(Ins::Act(op::GET_URL2, vec![0]));
                }
            },
            ("fscommand", 1..=2) => {
                let cmd = Self::arg_str(a, 0);
                let arg = if a.len() == 2 {
                    Self::arg_str(a, 1)
                } else {
                    Some("")
                };
                if let (Some(c), Some(x)) = (cmd, arg) {
                    let mut b = cstr(&format!("FSCommand:{c}"), v);
                    b.extend(cstr(x, v));
                    out.push(Ins::Act(op::GET_URL, b));
                } else {
                    out.push(Ins::Push(vec![Val::Str("FSCommand:".into())]));
                    self.expr(out, &a[0]);
                    out.push(Ins::Op(op::STRING_ADD));
                    match a.get(1) {
                        Some(x) => self.expr(out, x),
                        None => out.push(Ins::Push(vec![Val::Str(String::new())])),
                    }
                    out.push(Ins::Act(op::GET_URL2, vec![0]));
                }
            }
            ("trace", 1) => match self.cfg.trace.clone() {
                TraceMode::Omit => {}
                TraceMode::Normal => {
                    self.expr(out, &a[0]);
                    out.push(Ins::Op(op::TRACE));
                }
                TraceMode::Function(f) => {
                    self.expr(out, &a[0]);
                    out.push(Ins::Push(vec![Val::Int(1), Val::Str(f)]));
                    out.push(Ins::Op(op::CALL_FUNCTION));
                    out.push(Ins::Op(op::POP));
                }
            },
            ("startDrag", 1 | 2 | 6) => {
                if a.len() == 6 {
                    for x in &a[2..6] {
                        self.expr(out, x);
                    }
                    out.push(Ins::Push(vec![Val::Int(1)]));
                } else {
                    out.push(Ins::Push(vec![Val::Double(0.0)]));
                }
                match a.get(1).map(|e| &e.kind) {
                    None | Some(ExprKind::Bool(false)) => {
                        out.push(Ins::Push(vec![Val::Double(0.0)]))
                    }
                    Some(ExprKind::Bool(true)) => out.push(Ins::Push(vec![Val::Int(1)])),
                    Some(_) => self.expr(out, &a[1]),
                }
                self.expr(out, &a[0]);
                out.push(Ins::Op(op::START_DRAG));
            }
            ("duplicateMovieClip", 3) => {
                self.expr(out, &a[0]);
                self.expr(out, &a[1]);
                match self.constant(&a[2]) {
                    Some(Const::Num(d)) => out.push(Ins::Push(vec![num_val(16384.0 + d)])),
                    _ => {
                        out.push(Ins::Push(vec![Val::Int(16384)]));
                        self.expr(out, &a[2]);
                        out.push(Ins::Op(op::ADD2));
                    }
                }
                out.push(Ins::Op(op::CLONE_SPRITE));
            }
            ("removeMovieClip", 1) => {
                self.expr(out, &a[0]);
                out.push(Ins::Op(op::REMOVE_SPRITE));
            }
            ("call", 1) => {
                self.expr(out, &a[0]);
                out.push(Ins::Op(op::CALL));
            }
            // (legacy 5.5 counts a literal's letters itself.)
            ("length", 1) if matches!(self.constant(&a[0]), Some(Const::Str(s)) if s.is_ascii()) => {
                if let Some(Const::Str(s)) = self.constant(&a[0]) {
                    out.push(Ins::Push(vec![num_val(s.len() as f64)]));
                }
                return Some(true);
            }
            ("set", 2) => {
                self.expr(out, &a[0]);
                self.expr(out, &a[1]);
                if want {
                    out.push(Ins::Act(op::STORE_REGISTER, vec![0]));
                    out.push(Ins::Op(op::SET_VARIABLE));
                    out.push(Ins::Push(vec![Val::Reg(0)]));
                    return Some(true);
                }
                out.push(Ins::Op(op::SET_VARIABLE));
            }
            ("setProperty", 3) => {
                let idx = match &a[1].kind {
                    ExprKind::Ident(p) => prop_index(p, true),
                    _ => None,
                }?;
                self.expr(out, &a[0]);
                out.push(Ins::Push(vec![Val::Float(idx as f32)]));
                self.expr(out, &a[2]);
                out.push(Ins::Op(op::SET_PROPERTY));
            }
            _ => {
                // Value-returning built-ins.
                let code = match (name, a.len()) {
                    ("getTimer", 0) => op::GET_TIME,
                    ("getVersion", 0) => {
                        out.push(Ins::Push(vec![Val::Str("/:$version".into())]));
                        op::GET_VARIABLE
                    }
                    ("random", 1) => op::RANDOM_NUMBER,
                    ("int", 1) => op::TO_INTEGER,
                    ("chr", 1) => op::ASCII_TO_CHAR,
                    ("ord", 1) => op::CHAR_TO_ASCII,
                    ("mbchr", 1) => op::MB_ASCII_TO_CHAR,
                    ("mbord", 1) => op::MB_CHAR_TO_ASCII,
                    ("length", 1) => op::STRING_LENGTH,
                    ("mblength", 1) => op::MB_STRING_LENGTH,
                    ("substring", 3) => op::STRING_EXTRACT,
                    ("mbsubstring", 3) => op::MB_STRING_EXTRACT,
                    ("targetPath", 1) => op::TARGET_PATH,
                    ("Number", 1) => op::TO_NUMBER,
                    ("String", 1) => op::TO_STRING,
                    ("eval", 1) | ("get", 1) => op::GET_VARIABLE,
                    ("getProperty", 2) => {
                        let idx = match &a[1].kind {
                            ExprKind::Ident(p) => prop_index(p, true),
                            _ => None,
                        }?;
                        self.expr(out, &a[0]);
                        out.push(Ins::Push(vec![num_val(idx as f64)]));
                        out.push(Ins::Op(op::GET_PROPERTY));
                        return Some(true);
                    }
                    _ => return None,
                };
                for x in a {
                    self.expr(out, x);
                }
                out.push(Ins::Op(code));
                let _ = pos;
                return Some(true);
            }
        }
        Some(false)
    }

    fn method_flag(e: Option<&Expr>) -> u8 {
        match e.map(|e| &e.kind) {
            Some(ExprKind::Str(m)) if m.eq_ignore_ascii_case("GET") => 1,
            Some(ExprKind::Str(m)) if m.eq_ignore_ascii_case("POST") => 2,
            _ => 0,
        }
    }
}

pub fn cstr(s: &str, version: u8) -> Vec<u8> {
    let mut b = crate::emit::encode_str(s, version);
    b.push(0);
    b
}

/// ECMAScript ToString for numbers (enough for folding).
pub fn num_to_string(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        }
    } else if n == n.trunc() && n.abs() < 1e21 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// The dotted name of a member chain made only of identifiers.
pub fn dotted(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Ident(n) => Some(n.clone()),
        ExprKind::Member(o, p) => Some(format!("{}.{}", dotted(o)?, p)),
        _ => None,
    }
}

impl Gen<'_> {
    /// `_global.a.b.C` as a chain of lookups.
    fn global_path(&mut self, out: &mut Vec<Ins>, parts: &[&str]) {
        out.push(Ins::Push(vec![Val::Str("_global".into())]));
        out.push(Ins::Op(op::GET_VARIABLE));
        for p in parts {
            out.push(Ins::Push(vec![Val::Str(p.to_string())]));
            out.push(Ins::Op(op::GET_MEMBER));
        }
    }

    /// The class itself as the registration code names it: `_global.C` for a class in no
    /// package, `a.b.C` otherwise.
    fn class_self(&mut self, out: &mut Vec<Ins>, parts: &[&str]) {
        if parts.len() == 1 {
            self.global_path(out, parts);
        } else {
            self.qualified(out, &parts.join("."));
        }
    }

    /// Compiles a function built for the occasion (its layout is dropped afterwards, since
    /// layouts are keyed by address).
    fn temp_function(&mut self, out: &mut Vec<Ins>, f: &Function, class_method: Option<bool>) {
        self.function_in(out, f, class_method, false);
        self.layouts.clear();
    }

    /// The DoInitAction block that defines a class, laid out as legacy 5.5 does.
    pub fn class_block(&mut self, cls: &crate::classes::Class) -> Vec<Ins> {
        let mut out = Vec::new();
        let full = cls.name.clone();
        let parts: Vec<&str> = full.split('.').collect();
        // Packages.
        for k in 1..parts.len() {
            let l = self.label();
            self.global_path(&mut out, &parts[..k]);
            out.push(Ins::Op(op::NOT));
            out.push(Ins::Op(op::NOT));
            out.push(Ins::If(l));
            self.global_path(&mut out, &parts[..k - 1]);
            out.push(Ins::Push(vec![
                Val::Str(parts[k - 1].to_string()),
                Val::Double(0.0),
                Val::Str("Object".into()),
            ]));
            out.push(Ins::Op(op::NEW_OBJECT));
            out.push(Ins::Op(op::SET_MEMBER));
            out.push(Ins::Label(l));
            out.push(Ins::Op(op::POP));
        }
        let end = self.label();
        self.global_path(&mut out, &parts);
        out.push(Ins::Op(op::NOT));
        out.push(Ins::Op(op::NOT));
        out.push(Ins::If(end));
        // Permit debugging: the class's line (d2's Foo).
        if self.cfg.debug || self.cfg.lines {
            out.push(Ins::Line(cls.def.pos));
        }
        // The constructor, stored as the class.
        let (store_obj, last) = parts.split_at(parts.len() - 1);
        if store_obj.is_empty() || cls.def.is_interface {
            self.global_path(&mut out, store_obj);
        } else {
            self.qualified(&mut out, &store_obj.join("."));
        }
        out.push(Ins::Push(vec![Val::Str(last[0].to_string())]));
        let def = &cls.def;
        if def.is_interface {
            out.push(Ins::Function(
                Box::new(FuncHeader {
                    name: String::new(),
                    v2: None,
                    params: Vec::new(),
                }),
                Vec::new(),
            ));
            out.push(Ins::Op(op::SET_MEMBER));
            out.push(Ins::Label(end));
            out.push(Ins::Op(op::POP));
            return out;
        }
        let short = last[0];
        let ctor = def.members.iter().find_map(|m| match &m.kind {
            MemberKind::Method(f) if f.name.as_deref() == Some(short) && !m.mods.is_static => {
                Some(f.clone())
            }
            _ => None,
        });
        // A superclass whose source was not found still gets `super()` and Extends, by the name
        // as written (through the imports).
        let super_name = cls.superclass.clone().or_else(|| {
            cls.def.extends.as_ref().map(|t| {
                cls.scope
                    .imports
                    .get(&t.name)
                    .cloned()
                    .unwrap_or_else(|| t.name.clone())
            })
        });
        let has_super = super_name.is_some();
        let ctor = match ctor {
            Some(mut f) => {
                if has_super && !uses_super_call(f.body.as_deref().unwrap_or(&[])) {
                    let call = Stmt {
                        kind: StmtKind::Expr(Expr::new(
                            ExprKind::Call(
                                Box::new(Expr::new(ExprKind::Super, f.pos, f.pos.offset)),
                                Vec::new(),
                            ),
                            f.pos,
                            f.pos.offset,
                        )),
                        pos: f.pos,
                        end: f.pos.offset,
                    };
                    f.body.get_or_insert_with(Vec::new).insert(0, call);
                }
                f.name = None;
                Some(f)
            }
            None if has_super => {
                let pos = def.pos;
                let call = Stmt {
                    kind: StmtKind::Expr(Expr::new(
                        ExprKind::Call(
                            Box::new(Expr::new(ExprKind::Super, pos, pos.offset)),
                            Vec::new(),
                        ),
                        pos,
                        pos.offset,
                    )),
                    pos,
                    end: pos.offset,
                };
                Some(Function {
                    name: None,
                    params: Vec::new(),
                    ret: None,
                    body: Some(vec![call]),
                    pos,
                    end: pos.offset,
                })
            }
            None => None,
        };
        match &ctor {
            Some(f) => self.temp_function(&mut out, f, Some(false)),
            None => out.push(Ins::Function(
                Box::new(FuncHeader {
                    name: String::new(),
                    v2: None,
                    params: Vec::new(),
                }),
                Vec::new(),
            )),
        }
        out.push(Ins::Act(op::STORE_REGISTER, vec![1]));
        out.push(Ins::Op(op::SET_MEMBER));
        if let Some(sup) = &super_name {
            self.class_self(&mut out, &parts);
            let sup = sup.clone();
            self.qualified(&mut out, &sup);
            out.push(Ins::Op(op::EXTENDS));
        }
        out.push(Ins::Push(vec![Val::Reg(1), Val::Str("prototype".into())]));
        out.push(Ins::Op(op::GET_MEMBER));
        out.push(Ins::Act(op::STORE_REGISTER, vec![2]));
        out.push(Ins::Op(op::POP));
        if !cls.interfaces.is_empty() {
            for i in &cls.interfaces {
                let ip: Vec<&str> = i.split('.').collect();
                self.global_path(&mut out, &ip);
            }
            out.push(Ins::Push(vec![num_val(cls.interfaces.len() as f64)]));
            self.global_path(&mut out, &parts);
            out.push(Ins::Op(op::IMPLEMENTS_OP));
        }
        // Methods, in source order.
        let mut props: Vec<(String, bool)> = Vec::new();
        for m in &def.members {
            let (f, name, setter) = match &m.kind {
                MemberKind::Method(f) if f.name.as_deref() == Some(short) && !m.mods.is_static => {
                    continue;
                }
                MemberKind::Method(f) => (f, f.name.clone().unwrap_or_default(), None),
                MemberKind::Getter(f) => {
                    let n = f.name.clone().unwrap_or_default();
                    if !props.iter().any(|(p, s)| *p == n && *s == m.mods.is_static) {
                        props.push((n.clone(), m.mods.is_static));
                    }
                    (f, format!("__get__{n}"), None)
                }
                MemberKind::Setter(f) => {
                    let n = f.name.clone().unwrap_or_default();
                    if !props.iter().any(|(p, s)| *p == n && *s == m.mods.is_static) {
                        props.push((n.clone(), m.mods.is_static));
                    }
                    (f, format!("__set__{n}"), Some(n))
                }
                MemberKind::Var(_) => continue,
            };
            if f.body.is_none() {
                continue;
            }
            out.push(Ins::Push(vec![
                Val::Reg(if m.mods.is_static { 1 } else { 2 }),
                Val::Str(name),
            ]));
            match setter {
                Some(n) => {
                    // A setter returns the getter's value: `return this.__get__x();`.
                    let mut f2 = f.clone();
                    let pos = f.pos;
                    // A static setter calls the getter through the class.
                    let obj = if m.mods.is_static {
                        let mut e =
                            Expr::new(ExprKind::Ident(parts[0].to_string()), pos, pos.offset);
                        for p in &parts[1..] {
                            e = Expr::new(
                                ExprKind::Member(Box::new(e), p.to_string()),
                                pos,
                                pos.offset,
                            );
                        }
                        e
                    } else {
                        Expr::new(ExprKind::This, pos, pos.offset)
                    };
                    let ret = Stmt {
                        kind: StmtKind::Return(Some(Expr::new(
                            ExprKind::Call(
                                Box::new(Expr::new(
                                    ExprKind::Member(Box::new(obj), format!("__get__{n}")),
                                    pos,
                                    pos.offset,
                                )),
                                Vec::new(),
                            ),
                            pos,
                            pos.offset,
                        ))),
                        pos,
                        end: pos.offset,
                    };
                    f2.body.get_or_insert_with(Vec::new).push(ret);
                    f2.name = None;
                    self.temp_function(&mut out, &f2, Some(m.mods.is_static));
                    if let Some(Ins::Function(_, body)) = out.last_mut() {
                        body.push(Ins::Op(op::POP));
                    }
                }
                None => {
                    let mut f2 = f.clone();
                    f2.name = None;
                    self.temp_function(&mut out, &f2, Some(m.mods.is_static));
                }
            }
            out.push(Ins::Op(op::SET_MEMBER));
        }
        // Variables with an initial value, in source order.
        for m in &def.members {
            if let MemberKind::Var(v) = &m.kind
                && let Some(e) = &v.init
            {
                out.push(Ins::Push(vec![
                    Val::Reg(if m.mods.is_static { 1 } else { 2 }),
                    Val::Str(v.name.clone()),
                ]));
                let saved = self.fns.last().unwrap().is_static;
                self.cur().is_static = m.mods.is_static;
                self.cur().proto_init = !m.mods.is_static;
                self.expr(&mut out, e);
                self.cur().is_static = saved;
                self.cur().proto_init = false;
                out.push(Ins::Op(op::SET_MEMBER));
            }
        }
        // Properties.
        if self.cfg.rules.props_sorted {
            props.sort();
        }
        for (n, is_static) in props {
            let r = if is_static { 1 } else { 2 };
            let (has_get, has_set) = def.members.iter().fold((false, false), |(g, s), m| match &m
                .kind
            {
                MemberKind::Getter(f)
                    if f.name.as_deref() == Some(&n) && m.mods.is_static == is_static =>
                {
                    (true, s)
                }
                MemberKind::Setter(f)
                    if f.name.as_deref() == Some(&n) && m.mods.is_static == is_static =>
                {
                    (g, true)
                }
                _ => (g, s),
            });
            if has_set {
                out.push(Ins::Push(vec![
                    Val::Reg(r),
                    Val::Str(format!("__set__{n}")),
                ]));
                out.push(Ins::Op(op::GET_MEMBER));
            } else {
                out.push(Ins::Function(
                    Box::new(FuncHeader {
                        name: String::new(),
                        v2: None,
                        params: Vec::new(),
                    }),
                    Vec::new(),
                ));
            }
            if has_get {
                out.push(Ins::Push(vec![
                    Val::Reg(r),
                    Val::Str(format!("__get__{n}")),
                ]));
                out.push(Ins::Op(op::GET_MEMBER));
            } else {
                out.push(Ins::Function(
                    Box::new(FuncHeader {
                        name: String::new(),
                        v2: None,
                        params: Vec::new(),
                    }),
                    Vec::new(),
                ));
            }
            out.push(Ins::Push(vec![
                Val::Str(n.clone()),
                Val::Int(3),
                Val::Reg(r),
                Val::Str("addProperty".into()),
            ]));
            out.push(Ins::Op(op::CALL_METHOD));
        }
        // Permit debugging: ASSetPropFlags has the first member's line.
        if self.cfg.debug || self.cfg.lines {
            out.push(Ins::Line(def.members.first().map_or(def.pos, |m| m.pos)));
        }
        out.push(Ins::Push(vec![Val::Int(1), Val::Null]));
        self.class_self(&mut out, &parts);
        out.push(Ins::Push(vec![Val::Str("prototype".into())]));
        out.push(Ins::Op(op::GET_MEMBER));
        out.push(Ins::Push(vec![
            Val::Int(3),
            Val::Str("ASSetPropFlags".into()),
        ]));
        out.push(Ins::Op(op::CALL_FUNCTION));
        out.push(Ins::Label(end));
        out.push(Ins::Op(op::POP));
        out
    }
}

/// Whether a constructor body calls `super(...)` itself.
fn uses_super_call(stmts: &[Stmt]) -> bool {
    fn e(x: &Expr) -> bool {
        match &x.kind {
            ExprKind::Call(c, a) => matches!(c.kind, ExprKind::Super) || e(c) || a.iter().any(e),
            ExprKind::Member(o, _) => e(o),
            ExprKind::Assign(_, a, b) | ExprKind::Binary(_, a, b) | ExprKind::Logical(_, a, b) => {
                e(a) || e(b)
            }
            _ => false,
        }
    }
    fn s(x: &Stmt) -> bool {
        match &x.kind {
            StmtKind::Expr(x) => e(x),
            StmtKind::Block(b) => b.iter().any(s),
            StmtKind::If(_, t, f) => s(t) || f.as_ref().is_some_and(|f| s(f)),
            _ => false,
        }
    }
    stmts.iter().any(s)
}

/// The value of a constant boolean condition (`true`, `!false`, ...).
fn const_bool(e: &Expr) -> Option<bool> {
    match &e.kind {
        ExprKind::Bool(b) => Some(*b),
        ExprKind::Unary(UnOp::Not, x) => const_bool(x).map(|b| !b),
        _ => None,
    }
}

/// A member chain of names as a SWF 4 variable path: `_root.a.b` is "/a:b", `_parent.x` is
/// "../:x", `a.b` is "a:b".
fn swf4_path(e: &Expr) -> Option<String> {
    let d = dotted(e)?;
    let parts: Vec<&str> = d.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    let (last, init) = parts.split_last()?;
    let mut path = String::new();
    for (k, p) in init.iter().enumerate() {
        match *p {
            "_root" if k == 0 => path.push('/'),
            "_parent" => path.push_str("../"),
            "this" if k == 0 => {}
            p => {
                path.push_str(p);
                path.push('/');
            }
        }
    }
    if path.len() > 1 && path.ends_with('/') && !path.ends_with("../") {
        path.pop();
    }
    Some(format!("{path}:{last}"))
}

/// ECMAScript ToInt32.
fn to_i32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    m as u32 as i32
}

/// A string's numeric value for folding (NaN when it is not a number).
fn str_to_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return i64::from_str_radix(h, 16)
            .map(|v| v as f64)
            .unwrap_or(f64::NAN);
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// A call of a global function that legacy 5.5 compiles as an action without a value (such as
/// `gotoAndStop(...)`), even when a class member of that name is what is called.
fn is_action_call(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Call(c, _) if matches!(&c.kind, ExprKind::Ident(n) if matches!(crate::check::action(n).unwrap_or_default(),
        "gotoAndPlay" | "gotoAndStop" | "play" | "stop" | "nextFrame" | "prevFrame" | "nextScene" | "prevScene"
            | "stopAllSounds" | "toggleHighQuality" | "stopDrag" | "startDrag" | "getURL" | "loadMovie" | "loadMovieNum"
            | "unloadMovie" | "unloadMovieNum" | "loadVariables" | "loadVariablesNum" | "fscommand" | "trace"
            | "duplicateMovieClip" | "removeMovieClip" | "setProperty" | "call")))
}

/// The `var x:T` declarations of a statement list (not looking into functions).
fn collect_var_types(stmts: &[Stmt], out: &mut Vec<(String, String)>) {
    for s in stmts {
        match &s.kind {
            StmtKind::Var(vs) => {
                for v in vs {
                    if let Some(t) = &v.ty {
                        out.push((v.name.clone(), t.name.clone()));
                    }
                }
            }
            StmtKind::Block(b) => collect_var_types(b, out),
            StmtKind::If(_, t, e) => {
                collect_var_types(std::slice::from_ref(t), out);
                if let Some(e) = e {
                    collect_var_types(std::slice::from_ref(e), out);
                }
            }
            StmtKind::While(_, b)
            | StmtKind::DoWhile(b, _)
            | StmtKind::For(_, _, _, b)
            | StmtKind::ForIn(_, _, b)
            | StmtKind::With(_, b) => collect_var_types(std::slice::from_ref(b), out),
            _ => {}
        }
    }
}
