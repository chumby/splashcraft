//! The module as a class: its sections read, and everything but the functions' bodies written.

use crate::asm::{Asm, Pool, op};
use crate::func::{self, number, number_types, width};
use crate::{Error, Result, runtime, unsupported};
use as3c_abc::model::{
    Class, Exception, Instance, MethodInfo, Script, Trait, TraitData, class_flag, kind,
    method_flag, trait_kind,
};
use std::collections::{BTreeSet, HashSet};
use wasmparser::{
    ConstExpr, DataKind, ElementItems, ElementKind, ExternalKind, FuncType, FunctionBody, Operator,
    Parser, Payload, TypeRef, ValType, Validator, WasmFeatures,
};

/// A constant expression's value.
#[derive(Clone, Copy, Debug)]
enum Init {
    Const(ValType, u64),
    Global(u32),
    Func(Option<u32>),
}

pub(crate) struct Global {
    pub ty: ValType,
    init: Init,
    /// Its import, `module` and `name`.
    import: Option<(String, String)>,
}

#[derive(Default)]
pub(crate) struct Module<'m> {
    pub types: Vec<FuncType>,
    /// Every function's type, the imported ones first.
    funcs: Vec<u32>,
    imports: Vec<(String, String)>,
    pub globals: Vec<Global>,
    /// Each table's functions.
    tables: Vec<Vec<Option<u32>>>,
    /// Pages at the start, and at most.
    memory: Option<(u32, u32)>,
    data: Vec<(Init, &'m [u8])>,
    exports: Vec<(String, ExternalKind, u32)>,
    start: Option<u32>,
    bodies: Vec<FunctionBody<'m>>,
}

impl Module<'_> {
    /// Whether it imports functions of the system interface.
    pub fn wasi(&self) -> bool {
        self.imports.iter().any(|(m, _)| m == runtime::WASI)
    }
    pub fn func_type(&self, f: u32) -> &FuncType {
        &self.types[self.funcs[f as usize] as usize]
    }
    /// The first type equal to this one: types are compared by what they are.
    pub fn canonical(&self, t: u32) -> u32 {
        let ty = &self.types[t as usize];
        (self.types.iter().position(|x| x == ty)).map_or(t, |i| i as u32)
    }
}

pub(crate) struct Out {
    pub abc: Vec<u8>,
    pub api: Vec<String>,
    /// Those the constructor has to be given: not the system interface's.
    pub imports: Vec<String>,
    /// Whether the module uses the system interface.
    pub wasi: bool,
}

fn constant(e: &ConstExpr<'_>) -> Result<Init> {
    let mut r = e.get_operators_reader();
    let v = match r.read()? {
        Operator::I32Const { value } => Init::Const(ValType::I32, value as u32 as u64),
        Operator::I64Const { value } => Init::Const(ValType::I64, value as u64),
        Operator::F32Const { value } => {
            let v = f64::from(f32::from_bits(value.bits()));
            Init::Const(ValType::F32, v.to_bits())
        }
        Operator::F64Const { value } => Init::Const(ValType::F64, value.bits()),
        Operator::GlobalGet { global_index } => Init::Global(global_index),
        Operator::RefFunc { function_index } => Init::Func(Some(function_index)),
        Operator::RefNull { .. } => Init::Func(None),
        o => return unsupported(format!("the constant {o:?}")),
    };
    match r.read()? {
        Operator::End => Ok(v),
        _ => unsupported("constants that are computed"),
    }
}

fn read(wasm: &[u8]) -> Result<Module<'_>> {
    // What LLVM's compilers use unless told otherwise.
    let features = WasmFeatures::MVP
        | WasmFeatures::MUTABLE_GLOBAL
        | WasmFeatures::SATURATING_FLOAT_TO_INT
        | WasmFeatures::SIGN_EXTENSION
        | WasmFeatures::BULK_MEMORY
        | WasmFeatures::MULTI_VALUE
        | WasmFeatures::REFERENCE_TYPES;
    Validator::new_with_features(features).validate_all(wasm)?;
    let mut m = Module::default();
    for p in Parser::new(0).parse_all(wasm) {
        match p? {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    m.types.push(t?);
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i?;
                    let name = (i.module.to_string(), i.name.to_string());
                    match i.ty {
                        TypeRef::Func(t) => {
                            m.funcs.push(t);
                            m.imports.push(name);
                        }
                        TypeRef::Global(g) => {
                            number(g.content_type)?;
                            m.globals.push(Global {
                                ty: g.content_type,
                                init: Init::Func(None),
                                import: Some(name),
                            });
                        }
                        _ => {
                            return unsupported(format!(
                                "the import {}.{}: only functions and globals",
                                i.module, i.name
                            ));
                        }
                    }
                }
            }
            Payload::FunctionSection(s) => {
                for t in s {
                    m.funcs.push(t?);
                }
            }
            Payload::TableSection(s) => {
                for t in s {
                    let n = usize::try_from(t?.ty.initial).unwrap_or(usize::MAX);
                    if n > 1 << 20 {
                        return unsupported("a table of over a million functions");
                    }
                    m.tables.push(vec![None; n]);
                }
            }
            Payload::MemorySection(s) => {
                for t in s {
                    let t = t?;
                    // Addresses are ints: 2 GB less a page.
                    let most = 32767;
                    let first = t.initial;
                    if first > most {
                        return unsupported("a memory of 2 GB or more");
                    }
                    let max = t.maximum.unwrap_or(most).min(most);
                    m.memory = Some((first as u32, max as u32));
                }
            }
            Payload::GlobalSection(s) => {
                for g in s {
                    let g = g?;
                    number(g.ty.content_type)?;
                    m.globals.push(Global {
                        ty: g.ty.content_type,
                        init: constant(&g.init_expr)?,
                        import: None,
                    });
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e?;
                    m.exports.push((e.name.to_string(), e.kind, e.index));
                }
            }
            Payload::StartSection { func, .. } => m.start = Some(func),
            Payload::ElementSection(s) => {
                for e in s {
                    let e = e?;
                    let ElementKind::Active {
                        table_index,
                        offset_expr,
                    } = e.kind
                    else {
                        continue;
                    };
                    let Init::Const(_, at) = constant(&offset_expr)? else {
                        return unsupported("table contents at an imported address");
                    };
                    let mut funcs = Vec::new();
                    match e.items {
                        ElementItems::Functions(f) => {
                            for f in f {
                                funcs.push(Some(f?));
                            }
                        }
                        ElementItems::Expressions(_, x) => {
                            for x in x {
                                let Init::Func(f) = constant(&x?)? else {
                                    return unsupported("table contents that aren't functions");
                                };
                                funcs.push(f);
                            }
                        }
                    }
                    let table = &mut m.tables[table_index.unwrap_or(0) as usize];
                    let at = at as usize;
                    let Some(to) = table.get_mut(at..at + funcs.len()) else {
                        return Err(Error("table contents outside the table".into()));
                    };
                    to.copy_from_slice(&funcs);
                }
            }
            Payload::DataSection(s) => {
                for d in s {
                    let d = d?;
                    let DataKind::Active { offset_expr, .. } = d.kind else {
                        return unsupported("data copied by the program (passive segments)");
                    };
                    m.data.push((constant(&offset_expr)?, d.data));
                }
            }
            Payload::CodeSectionEntry(b) => m.bodies.push(b),
            _ => {}
        }
    }
    for &t in &m.funcs {
        number_types(&m.types[t as usize])?;
    }
    Ok(m)
}

/// Names a public method can't have: the base class's, Object's, and ActionScript's words.
fn taken(name: &str) -> bool {
    const WORDS: &str = "memory wasi readString writeString constructor toString valueOf hasOwnProperty \
        isPrototypeOf propertyIsEnumerable setPropertyIsEnumerable toLocaleString as break case \
        catch class const continue default delete do else extends false finally for function if \
        implements import in instanceof interface internal is native new null override package \
        private protected public return static super switch this throw to true try typeof use var \
        void while with each get set namespace include dynamic final";
    WORDS.split_whitespace().any(|w| w == name)
}

/// An export's name as an ActionScript one.
fn public_name(name: &str, used: &mut HashSet<String>) -> String {
    let ok = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let mut s: String = name.chars().map(|c| if ok(c) { c } else { '_' }).collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit() || c == '$') {
        s.insert(0, '_');
    }
    while taken(&s) || !used.insert(s.clone()) {
        s.push('_');
    }
    s
}

struct Writer<'a, 'm> {
    m: &'a Module<'m>,
    pool: Pool,
    traits: Vec<Trait>,
    int: u32,
    number: u32,
    void: u32,
    any: u32,
}

impl Writer<'_, '_> {
    fn type_name(&self, t: ValType) -> u32 {
        if matches!(t, ValType::I32 | ValType::I64) {
            self.int
        } else {
            self.number
        }
    }
    /// A method's signature, `extra` ints after the parameters.
    fn info(&self, ty: &FuncType, extra: usize) -> MethodInfo {
        let one = |&t: &ValType| std::iter::repeat_n(self.type_name(t), width(t) as usize);
        let mut params: Vec<u32> = ty.params().iter().flat_map(one).collect();
        params.extend(std::iter::repeat_n(self.int, extra));
        MethodInfo {
            params,
            return_type: ty
                .results()
                .first()
                .map_or(self.void, |&t| self.type_name(t)),
            ..Default::default()
        }
    }
    fn method(&mut self, name: u32, method: u32, k: u8) {
        self.traits.push(Trait {
            name,
            kind: k | trait_kind::FLAG_FINAL,
            data: TraitData::Method { disp_id: 0, method },
            metadata: Vec::new(),
        });
    }
    fn slot(&mut self, name: &str, type_name: u32) {
        let name = self.pool.private(name);
        self.traits.push(Trait {
            name,
            kind: trait_kind::SLOT,
            data: TraitData::Slot {
                slot_id: 0,
                type_name,
                value_index: 0,
                value_kind: 0,
            },
            metadata: Vec::new(),
        });
    }
    fn args(&self, ty: &FuncType) -> u32 {
        ty.params().iter().map(|&t| width(t)).sum()
    }
    /// Rounds the Number on top to an f32: ActionScript gives any Number.
    fn round(&mut self, a: &mut Asm) {
        let s = self.pool.public("", "$s");
        a.this_get(s);
        a.op(op::SF32, -2);
        a.this_get(s);
        a.op(op::LF32, 0);
    }
    /// The return of a function's result, on top of the stack.
    fn give_back(&self, a: &mut Asm, ty: &FuncType) {
        if ty.results().is_empty() {
            a.op(op::RETURNVOID, 0);
        } else {
            a.op(op::RETURNVALUE, -1);
        }
    }

    /// The methods `f0`, `f1`…: imported functions, then the module's.
    fn functions(&mut self) -> Result<()> {
        let m = self.m;
        for (i, _) in m.imports.iter().enumerate() {
            let ty = m.func_type(i as u32);
            let n = self.args(ty);
            let mut a = Asm::default();
            let slot = self.pool.private(&format!("i{i}"));
            a.this_get(slot);
            a.op(0x20, 1); // pushnull: no `this`
            for r in 1..=n {
                a.get(r);
            }
            a.op1(op::CALL, n, -(n as i32) - 1);
            match ty.results().first() {
                None => a.op(op::POP, -1),
                Some(ValType::I32 | ValType::I64) => a.op(op::CONVERT_I, 0),
                Some(ValType::F32) => {
                    self.round(&mut a);
                }
                Some(_) => a.op(op::CONVERT_D, 0),
            }
            self.give_back(&mut a, ty);
            let info = self.info(ty, 0);
            let method = self.pool.body(info, a, n + 1);
            self.function(i, method);
        }
        for (i, body) in m.bodies.iter().enumerate() {
            let i = i + m.imports.len();
            let ty = m.func_type(i as u32);
            let info = self.info(ty, 0);
            let method = func::translate(m, &mut self.pool, ty, info, body)
                .map_err(|e| Error(format!("function {i}: {}", e.0)))?;
            self.function(i, method);
        }
        let info = MethodInfo {
            params: vec![self.int; 4],
            return_type: self.int,
            ..Default::default()
        };
        let method = func::mul64(&mut self.pool, info);
        let name = self.pool.private(func::MUL64);
        self.method(name, method, trait_kind::METHOD);
        Ok(())
    }
    fn function(&mut self, i: usize, method: u32) {
        let name = self.pool.private(&format!("f{i}"));
        self.method(name, method, trait_kind::METHOD);
    }

    /// Calls through a table: a method for each type of function, its last parameter the
    /// place in the table, which picks the call.
    fn tables(&mut self) {
        let m = self.m;
        let types: BTreeSet<u32> = (0..m.types.len() as u32).map(|t| m.canonical(t)).collect();
        for (t, table) in m.tables.iter().enumerate() {
            for &k in &types {
                let ty = &m.types[k as usize];
                if number_types(ty).is_err() {
                    continue;
                }
                let n = self.args(ty);
                let mut a = Asm::default();
                let bad = a.label();
                let mut calls: Vec<(u32, usize)> = Vec::new();
                let cases: Vec<usize> = (table.iter())
                    .map(|f| match f {
                        Some(f) if m.canonical(m.funcs[*f as usize]) == k => {
                            if let Some(c) = calls.iter().find(|c| c.0 == *f) {
                                return c.1;
                            }
                            let l = a.label();
                            calls.push((*f, l));
                            l
                        }
                        _ => bad,
                    })
                    .collect();
                if !calls.is_empty() {
                    a.get(n + 1);
                    a.switch(&cases, bad);
                }
                for (f, l) in calls {
                    a.place(l, 0, false);
                    a.get(0);
                    for r in 1..=n {
                        a.get(r);
                    }
                    let name = self.pool.private(&format!("f{f}"));
                    a.call(name, n, !ty.results().is_empty());
                    self.give_back(&mut a, ty);
                }
                a.place(bad, 0, false);
                self.throw(&mut a, "no such function in the table");
                let info = self.info(ty, 1);
                let method = self.pool.body(info, a, n + 2);
                let name = self.pool.private(&format!("t{t}_{k}"));
                self.method(name, method, trait_kind::METHOD);
            }
        }
    }
    fn throw(&mut self, a: &mut Asm, why: &str) {
        a.get(0);
        let s = self.pool.string(why);
        a.op1(op::PUSHSTRING, s, 1);
        let trap = self.pool.public("", "$trap");
        a.call(trap, 1, true);
        a.op(op::THROW, -1);
    }

    /// Code run with the module's memory in place, and the last one put back however it ends.
    /// `old`: the register for that; the next is used for an error.
    fn guarded(&mut self, a: &mut Asm, old: u32, code: impl FnOnce(&mut Self, &mut Asm)) {
        let enter = self.pool.public("", "$enter");
        let leave = self.pool.public("", "$leave");
        a.get(0);
        a.call(enter, 0, true);
        a.set(old);
        let from = a.code.len() as u32;
        code(self, a);
        let to = a.code.len() as u32;
        let back = |a: &mut Asm| {
            a.get(0);
            a.get(old);
            a.call(leave, 1, false);
        };
        back(a);
        let done = a.label();
        a.branch(op::JUMP, done, 0);
        a.exceptions.push(Exception {
            from,
            to,
            target: a.code.len() as u32,
            exc_type: 0,
            var_name: 0,
        });
        a.depth = 0;
        a.stack(1);
        a.set(old + 1);
        back(a);
        a.get(old + 1);
        a.op(op::THROW, -1);
        a.place(done, 0, false);
    }

    /// The public methods.
    fn exports(&mut self, api: &mut Vec<String>) {
        let m = self.m;
        let mut used = HashSet::new();
        for (export, kind, index) in &m.exports {
            match kind {
                ExternalKind::Func | ExternalKind::FuncExact => {}
                ExternalKind::Global => {
                    self.getter(export, *index, &mut used, api);
                    continue;
                }
                _ => continue,
            }
            let ty = m.func_type(*index);
            let n = self.args(ty);
            let result = ty.results().first().copied();
            let mut a = Asm::default();
            let name = self.pool.private(&format!("f{index}"));
            self.guarded(&mut a, n + 1, |w, a| {
                a.get(0);
                let mut r = 1;
                for &t in ty.params() {
                    for _ in 0..width(t) {
                        a.get(r);
                        r += 1;
                    }
                    if t == ValType::F32 {
                        w.round(a);
                    }
                }
                a.call(name, n, result.is_some());
                if result.is_some() {
                    a.set(n + 3);
                }
            });
            if result.is_some() {
                a.get(n + 3);
            }
            self.give_back(&mut a, ty);
            let info = self.info(ty, 0);
            let method = self.pool.body(info, a, n + 4);
            let name = public_name(export, &mut used);
            let q = self.pool.public("", &name);
            self.method(q, method, trait_kind::METHOD);
            let as3 = |t: ValType| match t {
                ValType::I32 | ValType::I64 => "int",
                _ => "Number",
            };
            let params: Vec<String> = (ty.params().iter().enumerate())
                .map(|(i, &t)| match t {
                    ValType::I64 => format!("low{i}:int, high{i}:int"),
                    t => format!("a{i}:{}", as3(t)),
                })
                .collect();
            let result = result.map_or("void", as3);
            api.push(format!("function {name}({}):{result}", params.join(", ")));
        }
    }
    fn getter(&mut self, name: &str, g: u32, used: &mut HashSet<String>, api: &mut Vec<String>) {
        let ty = self.m.globals[g as usize].ty;
        if ty == ValType::I64 {
            return;
        }
        let mut a = Asm::default();
        let slot = self.pool.private(&format!("g{g}"));
        a.this_get(slot);
        a.op(op::RETURNVALUE, -1);
        let return_type = self.type_name(ty);
        let info = MethodInfo {
            return_type,
            ..Default::default()
        };
        let method = self.pool.body(info, a, 1);
        let name = public_name(name, used);
        let q = self.pool.public("", &name);
        self.method(q, method, trait_kind::GETTER);
        let t = if ty == ValType::I32 { "int" } else { "Number" };
        api.push(format!("function get {name}():{t}"));
    }

    fn push_init(&mut self, a: &mut Asm, init: Init) -> u32 {
        match init {
            Init::Const(ValType::I32, v) => a.int(&mut self.pool, v as u32 as i32),
            Init::Const(ValType::I64, v) => {
                a.int(&mut self.pool, v as u32 as i32);
                a.int(&mut self.pool, (v >> 32) as u32 as i32);
                return 2;
            }
            Init::Const(_, v) => a.double(&mut self.pool, v),
            Init::Global(g) => {
                for (_, name) in self.global_names(g) {
                    let name = self.pool.private(&name);
                    a.this_get(name);
                }
                return width(self.m.globals[g as usize].ty);
            }
            Init::Func(_) => a.op(0x20, 1),
        }
        1
    }
    fn global_names(&self, g: u32) -> Vec<(u32, String)> {
        let ty = self.m.globals[g as usize].ty;
        let t = self.type_name(ty);
        let mut names = vec![(t, format!("g{g}"))];
        if ty == ValType::I64 {
            names.push((t, format!("g{g}h")));
        }
        names
    }

    fn constructor(&mut self) -> Result<u32> {
        let m = self.m;
        for i in 0..m.imports.len() {
            self.slot(&format!("i{i}"), 0);
        }
        for g in 0..m.globals.len() as u32 {
            for (t, n) in self.global_names(g) {
                self.slot(&n, t);
            }
        }
        let mut a = Asm::default();
        a.get(0);
        a.op1(op::CONSTRUCTSUPER, 0, -1);
        let dom = self.pool.public("", "$dom");
        let domain = self.pool.public("flash.system", "ApplicationDomain");
        let current = self.pool.public("", "currentDomain");
        a.get(0);
        a.op1(op::GETLEX, domain, 1);
        a.op1(op::GETPROPERTY, current, 0);
        a.op1(op::SETPROPERTY, dom, -2);
        let imports = self.pool.public("", "$imports");
        a.get(0);
        a.get(1);
        a.op1(op::SETPROPERTY, imports, -2);
        let init = self.pool.public("", "$init");
        let (first, max) = m.memory.unwrap_or((0, 0));
        a.get(0);
        a.int(&mut self.pool, first as i32);
        a.int(&mut self.pool, max as i32);
        a.call(init, 2, false);

        let import = self.pool.public("", "$import");
        let globals = (m.globals.iter().enumerate())
            .filter_map(|(i, g)| Some((format!("g{i}"), g.import.as_ref()?)));
        let functions = (m.imports.iter().enumerate()).map(|(i, n)| (format!("i{i}"), n));
        for (slot, (module, name)) in functions.chain(globals) {
            a.get(0);
            a.get(0);
            for s in [module, name] {
                let s = self.pool.string(s);
                a.op1(op::PUSHSTRING, s, 1);
            }
            a.call(import, 2, true);
            let slot = self.pool.private(&slot);
            a.op1(op::SETPROPERTY, slot, -2);
        }
        for (i, g) in m.globals.iter().enumerate() {
            if g.import.is_some() {
                if g.ty == ValType::I64 {
                    return unsupported("an imported global of type i64");
                }
                continue;
            }
            let n = self.push_init(&mut a, g.init);
            let names = self.global_names(i as u32);
            debug_assert_eq!(names.len(), n as usize);
            for (_, name) in names.iter().rev() {
                a.get(0);
                a.op(op::SWAP, 0);
                let name = self.pool.private(name);
                a.op1(op::SETPROPERTY, name, -2);
            }
        }
        for (at, bytes) in &m.data {
            self.data(&mut a, *at, bytes);
        }
        if let Some(f) = m.start {
            let name = self.pool.private(&format!("f{f}"));
            self.guarded(&mut a, 2, |_, a| {
                a.get(0);
                a.call(name, 0, false);
            });
        }
        a.op(op::RETURNVOID, 0);
        let object = self.pool.public("", "Object");
        let info = MethodInfo {
            params: vec![object],
            // The imports may be left out.
            flags: method_flag::HAS_OPTIONAL,
            optional: vec![(kind::NULL.into(), kind::NULL)],
            ..Default::default()
        };
        Ok(self.pool.body(info, a, 4))
    }

    /// A data segment: its text written as text, the rest byte by byte, long runs of zeros
    /// left as they are.
    fn data(&mut self, a: &mut Asm, at: Init, bytes: &[u8]) {
        for (from, piece) in pieces(bytes) {
            let (name, s) = match piece {
                Piece::Text(s) => ("$text", s.to_string()),
                Piece::Bytes(b) => ("$data", b.iter().map(|&b| char::from(b)).collect()),
            };
            a.get(0);
            self.push_init(a, at);
            if from > 0 {
                a.int(&mut self.pool, from as i32);
                a.op(op::ADD_I, -1);
            }
            let s = self.pool.string(&s);
            a.op1(op::PUSHSTRING, s, 1);
            let name = self.pool.public("", name);
            a.call(name, 2, false);
        }
    }

    /// The class, and the script that defines it.
    fn class(&mut self, package: &str, name: &str, iinit: u32) {
        let mut a = Asm::default();
        a.op(op::RETURNVOID, 0);
        let any = MethodInfo {
            return_type: self.any,
            ..Default::default()
        };
        let cinit = self.pool.body(any.clone(), a, 1);
        let name = self.pool.public(package, name);
        let object = self.pool.public("", "Object");
        let mut bases = vec![object, self.pool.public(runtime::PACKAGE, runtime::BASE)];
        if self.m.wasi() {
            bases.push(self.pool.public(runtime::PACKAGE, runtime::WASI_BASE));
        }
        let base = bases[bases.len() - 1];
        self.pool.abc.instances.push(Instance {
            name,
            super_name: base,
            flags: class_flag::SEALED | class_flag::FINAL,
            iinit,
            traits: std::mem::take(&mut self.traits),
            ..Default::default()
        });
        self.pool.abc.classes.push(Class {
            cinit,
            traits: Vec::new(),
        });
        let mut a = Asm::default();
        a.get(0);
        a.op(op::PUSHSCOPE, -1);
        a.code.extend([op::GETSCOPEOBJECT, 0]);
        a.stack(1);
        for &c in &bases {
            a.op1(op::GETLEX, c, 1);
            a.op(op::PUSHSCOPE, -1);
        }
        a.op1(op::GETLEX, base, 1);
        a.op1(op::NEWCLASS, 0, 0);
        for _ in &bases {
            a.op(0x1d, 0); // popscope
        }
        a.op1(op::INITPROPERTY, name, -2);
        a.op(op::RETURNVOID, 0);
        a.scopes = 1 + bases.len() as u32;
        let init = self.pool.body(any, a, 1);
        self.pool.abc.scripts.push(Script {
            init,
            traits: vec![Trait {
                name,
                kind: trait_kind::CLASS,
                data: TraitData::Class {
                    slot_id: 1,
                    class: 0,
                },
                metadata: Vec::new(),
            }],
        });
    }
}

#[derive(Debug, PartialEq)]
enum Piece<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

/// A segment in pieces: text of some length by itself, runs of over 32 zeros left out.
fn pieces(bytes: &[u8]) -> Vec<(usize, Piece<'_>)> {
    const RUN: usize = 32;
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let zeros = bytes[at..].iter().take_while(|&&b| b == 0).count();
        if zeros >= RUN || at + zeros == bytes.len() {
            at += zeros;
            continue;
        }
        // Up to the next long run of zeros.
        let mut end = at + zeros;
        let mut run = 0;
        while end < bytes.len() && run < RUN {
            run = if bytes[end] == 0 { run + 1 } else { 0 };
            end += 1;
        }
        end -= run;
        let mut b = &bytes[at..end];
        let mut other = 0;
        while !b.is_empty() {
            // From here on: how much is text?
            let rest = &b[other..];
            let text = match std::str::from_utf8(rest) {
                Ok(s) => s,
                Err(e) => std::str::from_utf8(&rest[..e.valid_up_to()]).unwrap_or(""),
            };
            if text.len() >= RUN || other + text.len() == b.len() {
                if other > 0 {
                    out.push((at, Piece::Bytes(&b[..other])));
                }
                if !text.is_empty() {
                    out.push((at + other, Piece::Text(text)));
                }
                at += other + text.len();
                b = &b[other + text.len()..];
                other = 0;
            } else {
                other += text.len() + 1;
            }
        }
        at = end;
    }
    out
}

pub(crate) fn convert(wasm: &[u8], package: &str, name: &str) -> Result<Out> {
    let m = read(wasm)?;
    let mut pool = Pool::default();
    let [int, number, void] = ["int", "Number", "void"].map(|n| pool.public("", n));
    let mut w = Writer {
        m: &m,
        pool,
        traits: Vec::new(),
        int,
        number,
        void,
        any: 0,
    };
    let iinit = w.constructor()?;
    w.functions()?;
    w.tables();
    let mut api = Vec::new();
    w.exports(&mut api);
    w.class(package, name, iinit);
    Ok(Out {
        abc: as3c_abc::write(&w.pool.abc),
        api,
        imports: (m.imports.iter())
            .filter(|(m, n)| m != runtime::WASI || !wasi_function(n))
            .map(|(m, n)| format!("{m}.{n}"))
            .collect(),
        wasi: m.wasi(),
    })
}

fn wasi_function(name: &str) -> bool {
    (runtime::WASI_FUNCTIONS.split_whitespace()).any(|f| f == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_pieces() {
        let mut b = vec![0u8; 100];
        b.extend(b"hello, this is text long enough to go as text");
        b.extend([0xff, 0xfe, 1, 0x80]);
        b.extend([0; 50]);
        b.push(7);
        let mut back = vec![0u8; b.len()];
        let all = pieces(&b);
        for (at, p) in &all {
            let s = match p {
                Piece::Text(s) => s.as_bytes(),
                Piece::Bytes(b) => b,
            };
            back[*at..at + s.len()].copy_from_slice(s);
        }
        assert_eq!(back, b);
        assert_eq!(all.len(), 3, "{all:?}");
        assert_eq!(all[0].0, 100);
    }

    #[test]
    fn names() {
        let mut used = HashSet::new();
        let mut n = |s| public_name(s, &mut used);
        assert_eq!(n("add"), "add");
        assert_eq!(n("add"), "add_");
        assert_eq!(n("a.b"), "a_b");
        assert_eq!(n("memory"), "memory_");
        assert_eq!(n("1st"), "_1st");
    }
}
