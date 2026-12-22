//! Function analysis for legacy 5.5's function layout: which names a function preloads, which
//! variables go in registers, and how the registers are numbered.
//!
//! The rules were fitted to legacy 5.5's output:
//! - `this`, `arguments`, `super`, `_root`, `_parent`, `_global` are preloaded into registers
//!   1, 2, ... (in that order) when the function or a function nested in it uses them.
//! - Arguments the body uses and locals it declares live in registers, unless a nested
//!   function uses them.
//! - Register variables are sorted by a weighted use count, most used first; ties are broken
//!   by the order of legacy 5.5's 17-bucket symbol table.
//! - A function and the functions nested in it share one symbol table: nested functions'
//!   locals take numbers in the outer function too, leaving gaps.

use crate::ast::*;
use std::collections::{HashMap, HashSet};

pub const PRELOADS: [&str; 6] = ["this", "arguments", "super", "_root", "_parent", "_global"];
/// DefineFunction2 flags: (preload, suppress) for each of `PRELOADS`.
pub const PRELOAD_FLAGS: [(u16, u16); 6] = [(1, 2), (4, 8), (16, 32), (64, 0), (128, 0), (256, 0)];

/// The use-count rules for ordering register variables (fitted to legacy 5.5's output; kept as
/// parameters for experiments).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CountRules {
    /// Weight of a reference inside a loop, per nesting level.
    pub loop_weight: i64,
    /// The extra count of a local is weighted by the loop depth of its declaration.
    pub local_weighted: bool,
    /// A `var x = v` initialization is weighted by loop depth.
    pub init_weighted: bool,
    /// Extra count for parameters.
    pub param_bonus: i64,
    /// Extra count for `for (var x in o)` variables.
    pub forin_bonus: i64,
    /// Ties: higher bucket first.
    pub bucket_desc: bool,
    /// Ties within a bucket: later declaration first.
    pub decl_desc: bool,
    /// Extra count of a local (before weighting).
    pub local_base: i64,
    /// The `for (init; ...)` clause counts as inside the loop.
    pub for_init_in_loop: bool,
    /// Seeing an object-literal field sets the name's count to 2 x weight (instead of adding).
    pub field_reset: bool,
    /// 0: additive model fitted to the corpus; 1: legacy 5.5 model measured by the as2c session
    /// (linear weight 6*depth, `var`/fields set the count).
    pub model: u8,
    /// Experiment: `newline` folds to "\r" instead of "\n".
    pub newline_cr: bool,
    /// Experiment: `a = o.p` reads `o.p` plainly.
    pub rhs_plain: bool,
    /// Experiment: `addProperty` calls in name order instead of first appearance.
    pub props_sorted: bool,
    /// Experiment: no DefineFunction register caching.
    pub no_cache: bool,
    /// DefineFunction caching counts with legacy 5.5 model counts instead of raw uses.
    pub cache_seq: bool,
    /// Experiment: getters of intrinsic classes only when the type declares them itself.
    pub own_props_intrinsic: bool,
}

impl Default for CountRules {
    fn default() -> Self {
        CountRules {
            loop_weight: 5,
            local_weighted: true,
            init_weighted: true,
            param_bonus: 0,
            forin_bonus: 2,
            bucket_desc: true,
            decl_desc: false,
            local_base: 1,
            for_init_in_loop: true,
            field_reset: true,
            model: 1,
            newline_cr: false,
            rhs_plain: true,
            props_sorted: true,
            no_cache: false,
            cache_seq: true,
            own_props_intrinsic: true,
        }
    }
}

impl CountRules {
    /// Parses `name=value,...` overrides.
    pub fn parse(spec: &str) -> Self {
        let mut r = CountRules::default();
        for kv in spec.split(',') {
            let Some((k, v)) = kv.split_once('=') else {
                continue;
            };
            let b = v == "1" || v == "true";
            let n: i64 = v.parse().unwrap_or(0);
            match k.trim() {
                "loop_weight" => r.loop_weight = n,
                "local_weighted" => r.local_weighted = b,
                "init_weighted" => r.init_weighted = b,
                "param_bonus" => r.param_bonus = n,
                "forin_bonus" => r.forin_bonus = n,
                "bucket_desc" => r.bucket_desc = b,
                "decl_desc" => r.decl_desc = b,
                "local_base" => r.local_base = n,
                "for_init_in_loop" => r.for_init_in_loop = b,
                "field_reset" => r.field_reset = b,
                "model" => r.model = n as u8,
                "newline_cr" => r.newline_cr = b,
                "rhs_plain" => r.rhs_plain = b,
                "props_sorted" => r.props_sorted = b,
                "no_cache" => r.no_cache = b,
                "cache_seq" => r.cache_seq = b,
                "own_props_intrinsic" => r.own_props_intrinsic = b,
                _ => {}
            }
        }
        r
    }
}

/// The layout chosen for one function.
#[derive(Clone, Debug, Default)]
pub struct FuncInfo {
    /// DefineFunction2 (true) or DefineFunction.
    pub v2: bool,
    pub flags: u16,
    pub nregs: u8,
    /// Register of each preloaded name.
    pub preload: HashMap<String, u8>,
    /// Register of each variable (arguments and locals) kept in a register.
    pub regs: HashMap<String, u8>,
    /// Register of each parameter (0 when not in a register).
    pub param_regs: Vec<u8>,
    /// Locals declared by the function (in registers or not).
    pub locals: HashSet<String>,
    /// For debugging: (name, count, bucket, register) of each symbol in table order.
    pub debug: Vec<(String, i64, u32, u32)>,
    /// SWF 5/6 DefineFunction register caching (legacy 8): names kept in registers 1-3.
    pub cache: Vec<(String, u8)>,
    /// How many registers every function of the top-level tree saves and restores.
    pub cache_n: u8,
    /// Whether the function returns a value anywhere.
    pub returns_value: bool,
}

/// Legacy 5.5's symbol table hash: per byte `h = (h << 4) ^ (h >> 28) ^ c` on a signed 32-bit value
/// with an arithmetic shift; the bucket is `h` as unsigned mod 17.
pub fn bucket(name: &str) -> u32 {
    let mut h: i32 = 0;
    for &c in name.as_bytes() {
        h = (h.wrapping_shl(4)) ^ (h >> 28) ^ (c as i32);
    }
    (h as u32) % 17
}

/// One variable in a function's symbol table.
#[derive(Clone, Debug)]
struct Sym {
    name: String,
    count: i64,
    /// Insertion order in the shared symbol table.
    order: usize,
    is_param: bool,
    /// Set for object-literal field names: they take a register nothing uses.
    dummy: bool,
}

/// Per-function facts gathered in one walk.
#[derive(Default, Debug)]
struct Facts {
    params: Vec<String>,
    locals: Vec<String>,
    /// Names referenced in this function's own body (not nested ones), with weighted counts.
    refs: HashMap<String, i64>,
    /// Extra count per local from `var` declarations.
    decl_bonus: HashMap<String, i64>,
    /// For-in variables: their references are not weighted by loops.
    forin_vars: HashSet<String>,
    /// Preloadable names used here or in nested functions.
    preload_used: HashSet<String>,
    /// Object literal field names.
    obj_keys: Vec<String>,
    /// Uses of each object literal field name.
    key_uses: HashMap<String, i64>,
    /// Indices (into the analysis arena) of directly nested functions.
    children: Vec<usize>,
    /// First-seen order of every name entered in the symbol table: (name, kind) where kind
    /// 0 = param, 1 = local, 2 = object key.
    insertion: Vec<(String, u8)>,
    /// Field names already referenced when first seen as a field (no placeholder).
    key_prior_ref: HashSet<String>,
    /// Members of `this` seen so far in this function's own body (`this._x`): a field of
    /// such a name gets no placeholder either (corpus: appleTrailers Header, SubView).
    members_seen: HashSet<String>,
    /// Counts under legacy 5.5 model.
    seq: HashMap<String, i64>,
    /// Names that get no register (a for-in variable used before its loop).
    noreg: HashSet<String>,
    /// The function contains `with`: no registers at all.
    has_with: bool,
    /// Unweighted reference counts (register caching), preloadable names included.
    raw_refs: HashMap<String, i64>,
    returns_value: bool,
    /// Local function declarations (`function g() {}`) — named, never in registers.
    func_decls: HashSet<String>,
}

#[derive(Debug)]
pub struct Analysis {
    rules: CountRules,
    facts: Vec<Facts>,
    /// Function address → index.
    index: HashMap<usize, usize>,
}

/// Tells the analysis which free names are members of the class being compiled:
/// `Some(false)` an instance member (an implicit `this`), `Some(true)` a static one.
pub type MemberLookup<'m> = &'m dyn Fn(&str) -> Option<bool>;

/// Whether an action (`check::action`) is the clip's method in the function: `stop()` there
/// uses `this`.
pub type ClipMethod<'m> = &'m dyn Fn(&str) -> bool;

struct Walker<'a> {
    an: &'a mut Analysis,
    member: Option<MemberLookup<'a>>,
    clip: Option<ClipMethod<'a>>,
    /// Names declared by each enclosing function (innermost last).
    decls: Vec<HashSet<String>>,
    cur: usize,
    loop_depth: u32,
    /// Weight multiplier override for for-in variables.
    swf_version: u8,
}

fn fn_key(f: &Function) -> usize {
    f as *const Function as usize
}

impl Default for Analysis {
    fn default() -> Self {
        Self::new()
    }
}

impl Analysis {
    /// Analyses a function and all functions nested in it.
    pub fn new() -> Self {
        Analysis {
            rules: CountRules::default(),
            facts: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn add_function(
        &mut self,
        f: &Function,
        version: u8,
        member: Option<MemberLookup<'_>>,
        clip: Option<ClipMethod<'_>>,
    ) -> usize {
        let id = self.facts.len();
        self.facts.push(Facts::default());
        self.index.insert(fn_key(f), id);
        {
            let fa = &mut self.facts[id];
            for p in &f.params {
                fa.params.push(p.name.clone());
                fa.insertion.push((p.name.clone(), 0));
            }
        }
        let mut decl: HashSet<String> = f.params.iter().map(|p| p.name.clone()).collect();
        if let Some(b) = &f.body {
            crate::classes::collect_decls(b, &mut decl);
        }
        let mut w = Walker {
            an: self,
            member,
            clip,
            decls: vec![decl],
            cur: id,
            loop_depth: 0,
            swf_version: version,
        };
        if let Some(body) = &f.body {
            w.stmts(body);
        }
        id
    }

    /// Computes the layout of a top-level function (one not nested in another function) and
    /// of every function nested in it.
    pub fn layout(
        f: &Function,
        version: u8,
        member: Option<MemberLookup<'_>>,
        clip: Option<ClipMethod<'_>>,
        rules: CountRules,
    ) -> HashMap<usize, FuncInfo> {
        let mut an = Analysis::new();
        an.rules = rules;
        let root = an.add_function(f, version, member, clip);
        // Free names bubble up: compute each function's free names.
        let mut out = HashMap::new();
        let mut free_cache: HashMap<usize, HashSet<String>> = HashMap::new();
        an.free_names(root, &mut free_cache);
        let keys: Vec<(usize, usize)> = an.index.iter().map(|(k, v)| (*k, *v)).collect();
        let mut infos: HashMap<usize, FuncInfo> = HashMap::new();
        for &(_, id) in &keys {
            infos.insert(id, an.info(id, version, &free_cache));
        }
        an.allocate(root, &mut infos, &free_cache);
        // Register caching for DefineFunction (used when DefineFunction2 is not): one joint
        // table over the tree, like DefineFunction2's.
        let mut joint: Vec<(String, i64, usize, usize, bool)> = Vec::new(); // name, count, order, fn, takes outer number
        let mut order = vec![root];
        an.descendants(root, &mut order);
        let mut seq = 0usize;
        for &f in &order {
            for (n, c, is_local) in an.cache_candidates(f, &free_cache) {
                joint.push((n, c, seq, f, is_local));
                seq += 1;
            }
        }
        joint.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then(bucket(&b.0).cmp(&bucket(&a.0)))
                .then(a.2.cmp(&b.2))
        });
        let mut max_n = 0u8;
        for &f in &order {
            let mut list = Vec::new();
            let mut n = 1u8;
            for (name, _, _, owner, is_local) in &joint {
                if n > 3 {
                    break;
                }
                if *owner == f {
                    list.push((name.clone(), n));
                    n += 1;
                } else if f == root && *is_local {
                    n += 1;
                }
            }
            max_n = max_n.max(list.len() as u8);
            let consumed = n - 1;
            let i = infos.get_mut(&f).unwrap();
            // The outer function saves every register it numbered, gaps included.
            i.cache_n = if f == root && !list.is_empty() {
                consumed
            } else {
                list.iter().map(|(_, r)| *r).max().unwrap_or(0)
            };
            i.cache = list;
            i.returns_value = an.facts[f].returns_value;
        }
        let _ = max_n;
        for (k, id) in keys {
            out.insert(k, infos.remove(&id).unwrap());
        }
        out
    }

    /// Numbers the register variables of a top-level function and the functions nested in it:
    /// one joint sort; the top-level function's variables and nested locals take outer
    /// numbers (nested parameters don't); each nested function numbers its own variables in
    /// the joint order from its own preloads.
    fn allocate(
        &self,
        root: usize,
        infos: &mut HashMap<usize, FuncInfo>,
        cache: &HashMap<usize, HashSet<String>>,
    ) {
        let mut order = vec![root];
        self.descendants(root, &mut order);
        let mut joint: Vec<(Sym, usize)> = Vec::new();
        let mut seq = 0usize;
        for &f in &order {
            if !infos[&f].v2 {
                continue;
            }
            let mut syms = self.own_syms(f, cache, true);
            syms.sort_by_key(|s| (if s.is_param { 0 } else { 1 }, s.order));
            for mut s in syms {
                s.order = seq;
                seq += 1;
                joint.push((s, f));
            }
        }
        let mut sortable: Vec<(Sym, bool)> =
            joint.iter().map(|(s, f)| (s.clone(), *f == root)).collect();
        // Keep the owner alongside: sort indices instead.
        let mut idx: Vec<usize> = (0..joint.len()).collect();
        sort_syms(&mut sortable, &self.rules);
        let pos: HashMap<usize, usize> = sortable
            .iter()
            .enumerate()
            .map(|(i, (s, _))| (s.order, i))
            .collect();
        idx.sort_by_key(|i| pos[&joint[*i].0.order]);
        let sorted: Vec<&(Sym, usize)> = idx.iter().map(|i| &joint[*i]).collect();
        for &f in &order {
            let Some(info) = infos.get_mut(&f) else {
                continue;
            };
            if !info.v2 {
                info.param_regs = vec![0; self.facts[f].params.len()];
                continue;
            }
            let mut n = info.nregs as u32;
            for (s, owner) in &sorted {
                if *owner == f {
                    info.debug
                        .push((s.name.clone(), s.count, bucket(&s.name), n));
                    if !s.dummy && n < 256 {
                        info.regs.insert(s.name.clone(), n as u8);
                    }
                    n += 1;
                } else if f == root && !s.is_param {
                    info.debug
                        .push((format!("{}*", s.name), s.count, bucket(&s.name), n));
                    n += 1;
                }
            }
            info.nregs = n.min(255) as u8;
            info.param_regs = self.facts[f]
                .params
                .iter()
                .map(|p| info.regs.get(p).copied().unwrap_or(0))
                .collect();
        }
    }

    /// Raw use count of a name in a function and the functions nested in it.
    fn raw_count_deep(&self, id: usize, name: &str) -> i64 {
        let fa = &self.facts[id];
        let mut n = fa.raw_refs.get(name).copied().unwrap_or(0);
        for &c in &fa.children {
            if !self.declared(c).contains(name) {
                n += self.raw_count_deep(c, name);
            }
        }
        n
    }

    /// Names a DefineFunction keeps in registers 1-3: `this`, `_root`, `_parent`, `_global`
    /// (uses in nested functions count), arguments and locals, used at least 3 times; most
    /// used first.
    /// The names a DefineFunction could keep in a register: (name, count, is a local).
    fn cache_candidates(
        &self,
        id: usize,
        cache: &HashMap<usize, HashSet<String>>,
    ) -> Vec<(String, i64, bool)> {
        let fa = &self.facts[id];
        if fa.has_with {
            // `with` and `eval` need every variable by name.
            return Vec::new();
        }
        let captured = self.captured(id, cache);
        let mut cands: Vec<(String, i64, usize)> = Vec::new();
        for (k, n) in ["this", "_root", "_parent", "_global"].iter().enumerate() {
            let c = self.raw_count_deep(id, n);
            if c >= 3 {
                cands.push((n.to_string(), c, k));
            }
        }
        let mut seen = HashSet::new();
        for (k, (n, kind)) in fa.insertion.iter().enumerate() {
            if *kind == 2
                || captured.contains(n)
                || !seen.insert(n.clone())
                || PRELOADS.contains(&n.as_str())
            {
                continue;
            }
            let c = if self.rules.cache_seq {
                fa.seq.get(n).copied().unwrap_or(0)
            } else {
                fa.raw_refs.get(n).copied().unwrap_or(0)
            };
            if c >= 3 {
                cands.push((n.clone(), c, 10 + k));
            }
        }
        cands.sort_by_key(|c| c.2);
        cands
            .into_iter()
            .map(|(n, c, k)| {
                let local = k >= 10 && fa.locals.contains(&n);
                (n, c, local)
            })
            .collect()
    }

    fn declared(&self, id: usize) -> HashSet<String> {
        let fa = &self.facts[id];
        let mut d: HashSet<String> = fa.params.iter().cloned().collect();
        d.extend(fa.locals.iter().cloned());
        d.extend(fa.func_decls.iter().cloned());
        d
    }

    /// Names a function uses that it does not declare (including those of nested functions).
    fn free_names(
        &self,
        id: usize,
        cache: &mut HashMap<usize, HashSet<String>>,
    ) -> HashSet<String> {
        if let Some(s) = cache.get(&id) {
            return s.clone();
        }
        let fa = &self.facts[id];
        let decl = self.declared(id);
        let mut used: HashSet<String> = fa.refs.keys().cloned().collect();
        // Members of `this` count as uses too: a nested function's `this.reverse` keeps the outer
        // `reverse` named (legacy 5.5's mx.data.binding.Binding.setUpListener).
        used.extend(fa.members_seen.iter().cloned());
        for &c in &fa.children {
            used.extend(self.free_names(c, cache));
        }
        let free: HashSet<String> = used.into_iter().filter(|n| !decl.contains(n)).collect();
        cache.insert(id, free.clone());
        free
    }

    fn captured(&self, id: usize, cache: &HashMap<usize, HashSet<String>>) -> HashSet<String> {
        let mut c = HashSet::new();
        for &ch in &self.facts[id].children {
            if let Some(f) = cache.get(&ch) {
                c.extend(f.iter().cloned());
            }
        }
        c
    }

    fn preload_used(&self, id: usize) -> HashSet<String> {
        let mut s = self.facts[id].preload_used.clone();
        for &c in &self.facts[id].children {
            s.extend(self.preload_used(c));
        }
        s
    }

    /// The register symbols of one function (its own, not nested ones).
    fn own_syms(
        &self,
        id: usize,
        cache: &HashMap<usize, HashSet<String>>,
        include_params: bool,
    ) -> Vec<Sym> {
        let fa = &self.facts[id];
        let captured = self.captured(id, cache);
        let mut syms: Vec<Sym> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for (k, (name, kind)) in fa.insertion.iter().enumerate() {
            if seen.contains(name) || captured.contains(name) || PRELOADS.contains(&name.as_str()) {
                continue;
            }
            let refs = fa.refs.get(name).copied().unwrap_or(0);
            let is_local = fa.locals.contains(name);
            let is_param = fa.params.contains(name);
            match kind {
                0 => {
                    if !include_params || refs == 0 && !is_local {
                        continue;
                    }
                }
                1 => {}
                _ => {
                    // An object key that is not otherwise a name in the function.
                    if is_local
                        || is_param
                        || fa.key_prior_ref.contains(name)
                        || (self.rules.model != 1 && refs > 0)
                    {
                        continue;
                    }
                    seen.insert(name.clone());
                    let count = if self.rules.model == 1 {
                        fa.seq.get(name).copied().unwrap_or(0)
                    } else {
                        fa.key_uses.get(name).copied().unwrap_or(1)
                    };
                    syms.push(Sym {
                        name: name.clone(),
                        count,
                        order: k,
                        is_param: false,
                        dummy: true,
                    });
                    continue;
                }
            }
            if fa.func_decls.contains(name) && !is_local && !is_param {
                continue;
            }
            seen.insert(name.clone());
            let mut count = refs;
            if is_local {
                count += fa.decl_bonus.get(name).copied().unwrap_or(0);
            }
            if fa.forin_vars.contains(name) {
                count += self.rules.forin_bonus;
            }
            if is_param && !is_local {
                count += self.rules.param_bonus;
            }
            if self.rules.model == 1 {
                count = fa.seq.get(name).copied().unwrap_or(0);
                if fa.noreg.contains(name) {
                    continue;
                }
            }
            syms.push(Sym {
                name: name.clone(),
                count,
                order: k,
                is_param: is_param && !is_local,
                dummy: false,
            });
        }
        syms
    }

    fn descendants(&self, id: usize, out: &mut Vec<usize>) {
        for &c in &self.facts[id].children {
            out.push(c);
            self.descendants(c, out);
        }
    }

    fn info(&self, id: usize, _version: u8, cache: &HashMap<usize, HashSet<String>>) -> FuncInfo {
        let fa = &self.facts[id];
        let used = self.preload_used(id);
        let mut info = FuncInfo {
            locals: fa.locals.iter().cloned().collect(),
            ..Default::default()
        };
        let mut flags = 0u16;
        let mut next = 1u8;
        for (k, n) in PRELOADS.iter().enumerate() {
            if used.contains(*n) {
                flags |= PRELOAD_FLAGS[k].0;
                info.preload.insert(n.to_string(), next);
                next += 1;
            } else {
                flags |= PRELOAD_FLAGS[k].1;
            }
        }
        let own = self.own_syms(id, cache, true);
        info.v2 = (!own.is_empty() || !info.preload.is_empty())
            && !(self.rules.model == 1 && fa.has_with);
        info.nregs = next;
        info.flags = flags;
        info
    }
}

fn sort_syms(v: &mut [(Sym, bool)], r: &CountRules) {
    v.sort_by(|(a, _), (b, _)| {
        let bk = if r.bucket_desc {
            bucket(&b.name).cmp(&bucket(&a.name))
        } else {
            bucket(&a.name).cmp(&bucket(&b.name))
        };
        let dk = if r.decl_desc {
            b.order.cmp(&a.order)
        } else {
            a.order.cmp(&b.order)
        };
        b.count.cmp(&a.count).then(bk).then(dk)
    });
}

impl Walker<'_> {
    fn facts(&mut self) -> &mut Facts {
        &mut self.an.facts[self.cur]
    }

    fn weight(&self) -> i64 {
        self.an.rules.loop_weight.pow(self.loop_depth.min(6))
    }

    fn model1(&self) -> bool {
        self.an.rules.model == 1
    }

    /// Legacy 5.5 weight: 1 at depth 0, 6 per level below.
    fn w6(&self, d: u32) -> i64 {
        if d == 0 { 1 } else { 6 * d as i64 }
    }

    fn reference(&mut self, name: &str) {
        *self.facts().raw_refs.entry(name.to_string()).or_insert(0) += 1;
        if !self.decls.iter().any(|d| d.contains(name))
            && let Some(m) = self.member
        {
            match m(name) {
                Some(false) => {
                    self.facts().preload_used.insert("this".to_string());
                    return;
                }
                Some(true) => return,
                None => {}
            }
        }
        if PRELOADS.contains(&name) {
            self.facts().preload_used.insert(name.to_string());
            return;
        }
        let w = if self.an.facts[self.cur].forin_vars.contains(name) {
            1
        } else {
            self.weight()
        };
        *self.facts().refs.entry(name.to_string()).or_insert(0) += w;
        let w6 = self.w6(self.loop_depth);
        *self.facts().seq.entry(name.to_string()).or_insert(0) += w6;
    }

    fn insert(&mut self, name: &str, kind: u8) {
        let f = self.facts();
        if !f.insertion.iter().any(|(n, _)| n == name) {
            f.insertion.push((name.to_string(), kind));
        }
    }

    fn declare_local(&mut self, name: &str) {
        self.insert(name, 1);
        let w = self.weight();
        let f = self.facts();
        if !f.locals.iter().any(|n| n == name) {
            f.locals.push(name.to_string());
            let _ = f;
            // A local counts once more, weighted where it is first declared.
            let r = self.an.rules;
            let add = r.local_base * if r.local_weighted { w } else { 1 };
            *self.an.facts[self.cur]
                .decl_bonus
                .entry(name.to_string())
                .or_insert(0) += add;
        }
    }

    fn var_decl(&mut self, v: &VarDecl) {
        let first = !self.an.facts[self.cur].locals.iter().any(|n| n == &v.name);
        // A local first declared after a member of `this` of its name stays named (legacy 5.5's
        // mx.data.binding.FieldAccessor: `this.index` read, then `var index`).
        if first && self.model1() {
            let f = &self.an.facts[self.cur];
            if f.members_seen.contains(&v.name) && !f.params.contains(&v.name) {
                self.facts().noreg.insert(v.name.clone());
            }
        }
        self.declare_local(&v.name);
        if let Some(e) = &v.init {
            self.expr(e);
            let w = if self.an.rules.init_weighted {
                self.weight()
            } else {
                1
            };
            let bonus = if first { w } else { -w };
            *self.facts().decl_bonus.entry(v.name.clone()).or_insert(0) += bonus;
        }
        let w6 = self.w6(self.loop_depth);
        let set = if v.init.is_some() { 2 * w6 } else { w6 };
        self.facts().seq.insert(v.name.clone(), set);
    }

    fn nested(&mut self, f: &Function) {
        let saved = self.cur;
        let saved_depth = self.loop_depth;
        let id = self.an.facts.len();
        self.an.facts.push(Facts::default());
        self.an.index.insert(fn_key(f), id);
        self.an.facts[saved].children.push(id);
        for p in &f.params {
            self.an.facts[id].params.push(p.name.clone());
            self.an.facts[id].insertion.push((p.name.clone(), 0));
        }
        self.cur = id;
        self.loop_depth = 0;
        let mut decl: HashSet<String> = f.params.iter().map(|p| p.name.clone()).collect();
        if let Some(b) = &f.body {
            crate::classes::collect_decls(b, &mut decl);
        }
        self.decls.push(decl);
        if let Some(b) = &f.body {
            self.stmts(b);
        }
        self.decls.pop();
        self.cur = saved;
        self.loop_depth = saved_depth;
        let _ = self.swf_version;
    }

    fn stmts(&mut self, s: &[Stmt]) {
        for st in s {
            self.stmt(st);
        }
    }

    fn in_loop(&mut self, f: impl FnOnce(&mut Self)) {
        self.loop_depth += 1;
        f(self);
        self.loop_depth -= 1;
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Empty
            | StmtKind::Break
            | StmtKind::Continue
            | StmtKind::Import(..)
            | StmtKind::Strict => {}
            StmtKind::Expr(e) | StmtKind::Throw(e) => self.expr(e),
            StmtKind::Var(vs) => {
                for v in vs {
                    self.var_decl(v);
                }
            }
            StmtKind::Block(b) => self.stmts(b),
            StmtKind::If(c, t, e) => {
                self.expr(c);
                self.stmt(t);
                if let Some(e) = e {
                    self.stmt(e);
                }
            }
            StmtKind::While(c, b) => self.in_loop(|w| {
                w.expr(c);
                w.stmt(b);
            }),
            StmtKind::DoWhile(b, c) => self.in_loop(|w| {
                w.stmt(b);
                w.expr(c);
            }),
            StmtKind::For(init, c, u, b) => {
                let in_loop = self.an.rules.for_init_in_loop;
                if in_loop {
                    self.loop_depth += 1;
                }
                match init {
                    Some(ForInit::Var(vs)) => {
                        for v in vs {
                            self.var_decl(v);
                        }
                    }
                    Some(ForInit::Expr(e)) => self.expr(e),
                    None => {}
                }
                if in_loop {
                    self.loop_depth -= 1;
                }
                self.in_loop(|w| {
                    if let Some(c) = c {
                        w.expr(c);
                    }
                    if let Some(u) = u {
                        w.expr(u);
                    }
                    w.stmt(b);
                });
            }
            StmtKind::ForIn(v, o, b) => {
                let m1 = self.model1();
                match v {
                    ForInVar::Var(d) => {
                        if m1
                            && self.an.facts[self.cur].seq.contains_key(&d.name)
                            && !self.an.facts[self.cur].locals.contains(&d.name)
                        {
                            self.facts().noreg.insert(d.name.clone());
                        }
                        self.declare_local(&d.name);
                        if !m1 {
                            self.facts().forin_vars.insert(d.name.clone());
                        }
                    }
                    ForInVar::Expr(e) => {
                        if m1 {
                            self.in_loop(|w| w.expr(e));
                        } else {
                            self.expr(e);
                        }
                    }
                }
                self.in_loop(|w| {
                    w.expr(o);
                    w.stmt(b);
                });
                if let ForInVar::Var(d) = v {
                    let w6 = self.w6(self.loop_depth + 1);
                    self.facts().seq.insert(d.name.clone(), w6);
                }
            }
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    self.facts().returns_value = true;
                    self.expr(e);
                }
            }
            StmtKind::Switch(v, cases) => {
                self.expr(v);
                for c in cases {
                    if let Some(t) = &c.test {
                        self.expr(t);
                    }
                    self.stmts(&c.body);
                }
            }
            StmtKind::Try(b, c, f) => {
                self.stmts(b);
                for c in c {
                    self.stmts(&c.body);
                }
                if let Some(f) = f {
                    self.stmts(f);
                }
            }
            StmtKind::With(o, b) => {
                self.facts().has_with = true;
                self.expr(o);
                self.stmt(b);
            }
            StmtKind::TellTarget(o, b) => {
                self.expr(o);
                self.stmt(b);
            }
            StmtKind::IfFrameLoaded(sc, f, b) => {
                if let Some(sc) = sc {
                    self.expr(sc);
                }
                self.expr(f);
                self.stmt(b);
            }
            StmtKind::Function(f) => {
                if let Some(n) = &f.name {
                    self.facts().func_decls.insert(n.clone());
                }
                self.nested(f);
            }
            StmtKind::Class(_) => {}
            StmtKind::On(_, b) | StmtKind::OnClipEvent(_, b) | StmtKind::InitClip(_, b) => {
                self.stmts(b)
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Num(..)
            | ExprKind::Str(_)
            | ExprKind::Bool(_)
            | ExprKind::Null
            | ExprKind::Undefined
            | ExprKind::Path(_) => {}
            ExprKind::This => self.reference("this"),
            ExprKind::Super => self.reference("super"),
            ExprKind::Ident(n) => self.reference(n),
            ExprKind::Array(v) | ExprKind::Seq(v) => {
                for x in v {
                    self.expr(x);
                }
            }
            ExprKind::Object(v) => {
                for (k, x) in v {
                    self.insert(k, 2);
                    if self.model1() {
                        let f = &mut self.an.facts[self.cur];
                        if !f.obj_keys.contains(k)
                            && (f.raw_refs.contains_key(k) || f.members_seen.contains(k))
                        {
                            f.key_prior_ref.insert(k.clone());
                        }
                        self.expr(x);
                        let w6 = 2 * self.w6(self.loop_depth);
                        self.facts().seq.insert(k.clone(), w6);
                        let f = self.facts();
                        if !f.obj_keys.contains(k) {
                            f.obj_keys.push(k.clone());
                        }
                        continue;
                    }
                    let w = 2 * self.weight();
                    if self.an.rules.field_reset {
                        self.facts().key_uses.insert(k.clone(), w);
                        // A local or argument of the same name starts over from here.
                        let f = &mut self.an.facts[self.cur];
                        if f.locals.contains(k) || f.params.contains(k) {
                            f.refs.insert(k.clone(), w);
                            f.decl_bonus.insert(k.clone(), 0);
                        }
                    } else {
                        *self.facts().key_uses.entry(k.clone()).or_insert(0) += w;
                    }
                    let f = self.facts();
                    if !f.obj_keys.contains(k) {
                        f.obj_keys.push(k.clone());
                    }
                    self.expr(x);
                }
            }
            ExprKind::Function(f) => self.nested(f),
            ExprKind::Member(o, name) => {
                self.expr(o);
                if matches!(o.kind, ExprKind::This) {
                    self.facts().members_seen.insert(name.clone());
                }
            }
            ExprKind::Index(o, i) => {
                self.expr(o);
                self.expr(i);
            }
            ExprKind::Call(c, a) | ExprKind::New(c, a) => {
                if matches!(&c.kind, ExprKind::Ident(n) if n == "eval")
                    && matches!(e.kind, ExprKind::Call(..))
                {
                    // eval() needs the variables by name.
                    self.facts().has_with = true;
                }
                // An action's name is no variable's or member's, but the clip's method is `this`'s.
                match &c.kind {
                    ExprKind::Ident(n)
                        if !c.paren
                            && matches!(e.kind, ExprKind::Call(..))
                            && crate::check::action(n).is_some() =>
                    {
                        let name = crate::check::action(n).unwrap_or_default();
                        if self.clip.is_some_and(|f| f(name)) {
                            self.facts().preload_used.insert("this".to_string());
                        }
                    }
                    _ => self.expr(c),
                }
                for x in a {
                    self.expr(x);
                }
            }
            ExprKind::Unary(_, x) | ExprKind::Delete(x) => self.expr(x),
            ExprKind::Update { target, .. } => self.expr(target),
            ExprKind::Binary(_, a, b) | ExprKind::Logical(_, a, b) | ExprKind::Assign(_, a, b) => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Cond(a, b, c) => {
                self.expr(a);
                self.expr(b);
                self.expr(c);
            }
        }
    }
}
