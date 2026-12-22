//! Port of ASC's `FlowGraphEmitter`: basic blocks of the method being analyzed, their edges,
//! and reaching definitions (gen/kill/in/out bit sets) over the definition numbers handed
//! out by `NewDef`. FlowAnalyzer drives it through the emitter calls (`If`, `LoopBegin`, …).

use super::cx::Cx;
use super::world::{BitSet, K_GET};
use as3c_syntax::NodeId;

/// Node.MAX_DEF_BITS.
pub const MAX_DEF_BITS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);

/// ASC `util.Block`.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub def_bits: Option<BitSet>,
    pub gen_bits: Option<BitSet>,
    pub kill_bits: Option<BitSet>,
    pub in_bits: Option<BitSet>,
    pub out_bits: Option<BitSet>,
    pub is_terminal: bool,
    pub preds: Vec<usize>,
    pub succs: Vec<usize>,
}

#[derive(Debug, Default)]
pub struct FlowGraph {
    /// Every Block ever made (nodes keep references to old ones).
    pub arena: Vec<Block>,
    has_leader: bool,
    /// The current method's blocks (ASC's `blocks` list), as arena ids.
    pub blocks: Vec<BlockId>,
    defs: Vec<Option<NodeId>>,
    cur_block: usize,
    def_count: usize,
    within_try_block: i32,
    max_temp_count: i32,
    cur_temp_count: i32,
    if_addrs: Vec<usize>,
    else_addrs: Vec<usize>,
    loopbegin_addrs: Vec<usize>,
    break_addrs: Vec<Vec<usize>>,
    continue_addrs: Vec<Vec<usize>>,
    switchbegin_addrs: Vec<usize>,
    case_addrs: Vec<Vec<usize>>,
    default_addrs: Vec<usize>,
    seen_default_case: Vec<i32>,
    current_with_count: i32,
    with_count: Vec<i32>,
    try_addrs: Vec<usize>,
    catch_addrs: Vec<Vec<usize>>,
}

impl FlowGraph {
    /// `new FlowGraphEmitter(cx, scriptname, show_blocks)`.
    pub fn new() -> FlowGraph {
        let mut g = FlowGraph { has_leader: true, ..Default::default() };
        g.init_graph();
        g.enter_block();
        g
    }

    fn new_block(&mut self) -> BlockId {
        self.arena.push(Block::default());
        BlockId(self.arena.len() as u32 - 1)
    }

    pub fn blk(&self, b: usize) -> &Block {
        &self.arena[self.blocks[b].0 as usize]
    }

    fn blk_mut(&mut self, b: usize) -> &mut Block {
        let id = self.blocks[b].0 as usize;
        &mut self.arena[id]
    }

    pub fn block(&self, id: BlockId) -> &Block {
        &self.arena[id.0 as usize]
    }

    pub fn enter_block(&mut self) {
        if self.has_leader {
            self.has_leader = false;
            let b = self.new_block();
            self.blocks.push(b);
            self.cur_block += 1;
        }
    }

    /// `NewDef(node)`: a new definition number in the current block.
    pub fn new_def(&mut self, node: NodeId) -> Option<BitSet> {
        let mut def_mask = None;
        if self.def_count >= MAX_DEF_BITS {
            for i in 0..self.blocks.len() {
                self.blk_mut(i).def_bits = None;
            }
        } else {
            def_mask = BitSet::set_bit(None, self.def_count, true);
            if self.defs.len() <= self.def_count {
                self.defs.resize(self.def_count + 1, None);
            }
            self.defs[self.def_count] = Some(node);
            let dc = self.def_count;
            let cb = self.cur_block;
            let b = self.blk_mut(cb);
            b.def_bits = BitSet::set_bit(b.def_bits.take(), dc, true);
        }
        self.def_count += 1;
        def_mask
    }

    pub fn get_defs(&self, def_bits: &Option<BitSet>) -> Vec<Option<NodeId>> {
        let mut out = Vec::new();
        let mut i = BitSet::next_set_bit(def_bits, 0);
        while let Some(n) = i {
            out.push(self.defs.get(n).copied().flatten());
            i = BitSet::next_set_bit(def_bits, n + 1);
        }
        out
    }

    pub fn get_block_index(&mut self) -> usize {
        self.has_leader = true;
        self.cur_block
    }

    /// `getBlock()`: the current Block object.
    pub fn get_block(&self) -> BlockId {
        self.blocks[self.cur_block]
    }

    pub fn add_stmt_to_block(&mut self) {
        if !self.has_leader {
            self.has_leader = true;
        }
    }

    pub fn enter_terminal_block(&mut self) {
        self.enter_block();
        let cb = self.cur_block;
        self.blk_mut(cb).is_terminal = true;
        self.add_stmt_to_block();
        self.enter_block();
    }

    pub fn add_edge(&mut self, b1: usize, b2: usize) {
        if self.blk(b1).is_terminal {
            return;
        }
        if !self.blk(b1).succs.contains(&b2) {
            self.blk_mut(b1).succs.push(b2);
        }
        if !self.blk(b2).preds.contains(&b1) {
            self.blk_mut(b2).preds.push(b1);
        }
    }

    pub fn init_graph(&mut self) {
        self.blocks.clear();
        self.cur_block = 0;
        self.has_leader = true;
        let b = self.new_block();
        self.blocks.push(b);
    }

    pub fn calc_gen_and_kill(&mut self, cx: &mut Cx, node_ref: &mut dyn FnMut(&mut Cx, NodeId) -> Option<super::world::RefId>) {
        let mut gen_bits: Option<BitSet> = None;
        let mut kill_bits: Option<BitSet> = None;
        for i in 0..self.blocks.len() {
            let defbits = self.blk(i).def_bits.clone();
            let mut n = BitSet::next_set_bit(&defbits, 0);
            while let Some(d) = n {
                if let Some(Some(node)) = self.defs.get(d).copied()
                    && let Some(r) = node_ref(cx, node)
                    && let Some(slot) = cx.ref_slot_kind(r, K_GET)
                {
                    gen_bits = BitSet::set_bit(None, d, true);
                    let db = cx.s(slot).def_bits.clone();
                    kill_bits = if db.is_some() { BitSet::xor(&db, &gen_bits) } else { gen_bits.clone() };
                }
                let b = self.blk_mut(i);
                b.gen_bits = BitSet::reset_set(b.gen_bits.take(), &kill_bits, &gen_bits);
                b.kill_bits = BitSet::reset_set(b.kill_bits.take(), &gen_bits, &kill_bits);
                n = BitSet::next_set_bit(&defbits, d + 1);
            }
        }
    }

    pub fn calc_in_and_out(&mut self) {
        for i in 0..self.blocks.len() {
            let b = self.blk_mut(i);
            b.in_bits = None;
            b.out_bits = BitSet::copy(&b.gen_bits);
        }
        loop {
            let mut change = false;
            for i in 0..self.blocks.len() {
                let mut terminal_preds = 0;
                let preds = self.blk(i).preds.clone();
                for &p in &preds {
                    let pout = self.blk(p).out_bits.clone();
                    let b = self.blk_mut(i);
                    b.in_bits = BitSet::set(b.in_bits.take(), &pout);
                    if p != 0 && self.blk(p).preds.is_empty() {
                        terminal_preds += 1;
                    }
                }
                if terminal_preds == preds.len() && !self.blk(i).is_terminal {
                    let b = self.blk_mut(i);
                    b.is_terminal = true;
                    b.preds.clear();
                    change = true;
                }
                let b = self.blk(i);
                let out = BitSet::reset_set(BitSet::copy(&b.in_bits), &b.kill_bits, &b.gen_bits);
                if !BitSet::equals(&b.out_bits, &out) {
                    change = true;
                    self.blk_mut(i).out_bits = out;
                }
            }
            if !change {
                break;
            }
        }
    }

    // ---------------------------------------------------------------- emitter calls

    pub fn start_method(&mut self) {
        self.init_graph();
        self.enter_block();
        let cb = self.cur_block;
        // cur_block - 1 is block 0 after InitGraph + EnterBlock.
        self.add_edge(cb - 1, cb);
        self.cur_temp_count = 0;
        self.max_temp_count = 0;
    }

    pub fn finish_method(&mut self, cx: &mut Cx, node_ref: &mut dyn FnMut(&mut Cx, NodeId) -> Option<super::world::RefId>) {
        if !self.has_leader {
            self.blocks.pop();
            self.cur_block = self.cur_block.wrapping_sub(1);
        }
        self.calc_gen_and_kill(cx, node_ref);
        self.calc_in_and_out();
    }

    pub fn allocate_temp(&mut self) -> i32 {
        let temp = self.cur_temp_count;
        self.cur_temp_count += 1;
        if self.cur_temp_count > self.max_temp_count {
            self.max_temp_count = self.cur_temp_count;
        }
        temp - 1
    }

    pub fn free_temp(&mut self) {
        self.cur_temp_count -= 1;
    }

    pub fn temp_count(&self) -> i32 {
        self.max_temp_count
    }

    pub fn break_(&mut self, loop_index: i32) {
        if loop_index >= 0 && (loop_index as usize) < self.break_addrs.len() {
            self.add_stmt_to_block();
            let cb = self.cur_block;
            self.break_addrs[loop_index as usize].push(cb);
        }
        self.enter_block();
    }

    pub fn continue_(&mut self, loop_index: i32) {
        if loop_index >= 0 && (loop_index as usize) < self.continue_addrs.len() {
            self.add_stmt_to_block();
            let cb = self.cur_block;
            self.continue_addrs[loop_index as usize].push(cb);
        }
        self.enter_block();
    }

    pub fn case_label(&mut self, is_default: bool) {
        self.enter_block();
        let cb = self.cur_block;
        if !self.case_addrs.last().unwrap().is_empty() {
            self.add_edge(cb - 1, cb);
        }
        if is_default {
            if *self.seen_default_case.last().unwrap() == 0 {
                self.default_addrs.push(cb);
                self.case_addrs.last_mut().unwrap().push(cb);
                *self.seen_default_case.last_mut().unwrap() = 1;
            }
        } else {
            self.case_addrs.last_mut().unwrap().push(cb);
        }
    }

    pub fn try_(&mut self) {
        self.within_try_block += 1;
        self.enter_block();
        let cb = self.cur_block;
        self.add_edge(cb - 1, cb);
        self.try_addrs.push(cb);
        self.catch_addrs.push(Vec::new());
    }

    pub fn catch(&mut self) {
        self.enter_block();
        let cb = self.cur_block;
        self.catch_addrs.last_mut().unwrap().push(cb);
    }

    pub fn catch_clauses_end(&mut self) {
        if self.within_try_block > 0 {
            self.within_try_block -= 1;
        }
        self.enter_block();
        let catch_list = self.catch_addrs.last().unwrap().clone();
        let try_start = *self.try_addrs.last().unwrap();
        // ASC reads catch_list.at(0); an empty list throws there.
        let try_end = catch_list.first().copied().unwrap_or(try_start);
        for i in try_start..try_end {
            for &c in &catch_list {
                self.add_edge(i, c);
            }
        }
        let cb = self.cur_block;
        for i in try_start..cb {
            self.add_edge(i, cb);
        }
    }

    pub fn finally_clause_end(&mut self) {
        self.try_addrs.pop();
        self.catch_addrs.pop();
    }

    pub fn throw(&mut self) {
        if self.within_try_block == 0 {
            self.add_stmt_to_block();
            self.enter_terminal_block();
        }
    }

    pub fn switch_table(&mut self) {
        self.add_stmt_to_block();
        let default_addr = self.default_addrs.pop().unwrap_or(0);
        let cb = self.cur_block;
        self.add_edge(cb, default_addr);
        let case_addr = self.case_addrs.pop().unwrap_or_default();
        for c in case_addr {
            self.add_edge(cb, c);
        }
        self.enter_block();
    }

    pub fn if_(&mut self) {
        self.add_stmt_to_block();
        let b = self.get_block_index();
        self.if_addrs.push(b);
        self.enter_block();
        let cb = self.cur_block;
        self.add_edge(cb - 1, cb);
    }

    pub fn patch_if(&mut self) {
        let if_index = self.if_addrs.pop().unwrap();
        self.enter_block();
        let cb = self.cur_block;
        self.add_edge(if_index, cb);
    }

    pub fn else_(&mut self) {
        let b = self.get_block_index();
        self.else_addrs.push(b);
        self.enter_block();
    }

    pub fn patch_break(&mut self) {
        let mut ba = self.break_addrs.pop().unwrap_or_default();
        let cb = self.cur_block;
        while let Some(b) = ba.pop() {
            self.add_edge(b, cb);
        }
    }

    pub fn patch_continue(&mut self) {
        let mut ca = self.continue_addrs.pop().unwrap_or_default();
        let cb = self.cur_block;
        while let Some(c) = ca.pop() {
            self.add_edge(c, cb);
        }
    }

    pub fn patch_else(&mut self) {
        let else_index = self.else_addrs.pop().unwrap();
        self.enter_block();
        let cb = self.cur_block;
        self.add_edge(else_index, cb);
        self.add_edge(cb - 1, cb);
    }

    pub fn return_(&mut self) {
        self.add_stmt_to_block();
        if self.within_try_block == 0 {
            self.enter_terminal_block();
        }
    }

    pub fn label_statement_begin(&mut self) {
        self.break_addrs.push(Vec::new());
    }

    pub fn label_statement_end(&mut self) {
        self.patch_break();
    }

    pub fn loop_begin(&mut self) {
        self.add_stmt_to_block();
        self.break_addrs.push(Vec::new());
        self.continue_addrs.push(Vec::new());
        let cb = self.cur_block;
        self.loopbegin_addrs.push(cb + 1);
        self.with_count.push(self.current_with_count);
        self.enter_block();
    }

    pub fn loop_end(&mut self) {
        let cb = self.cur_block;
        let lb = *self.loopbegin_addrs.last().unwrap();
        self.add_edge(cb, lb);
        self.enter_block();
        let cb = self.cur_block;
        self.add_edge(cb - 1, cb);
        self.loopbegin_addrs.pop();
        self.with_count.pop();
    }

    pub fn patch_loop_begin(&mut self) {
        self.enter_block();
        let cb = self.cur_block;
        self.add_edge(cb - 1, cb);
        let lb = *self.loopbegin_addrs.last().unwrap();
        self.add_edge(lb - 1, cb);
    }

    pub fn patch_switch_begin(&mut self) {
        let sb = self.switchbegin_addrs.pop().unwrap();
        self.seen_default_case.pop();
        self.enter_block();
        let cb = self.cur_block;
        self.add_edge(sb, cb);
    }

    pub fn switch_begin(&mut self) {
        self.add_stmt_to_block();
        self.seen_default_case.push(0);
        self.case_addrs.push(Vec::new());
        self.break_addrs.push(Vec::new());
        self.continue_addrs.push(Vec::new());
        let b = self.get_block_index();
        self.switchbegin_addrs.push(b);
        self.enter_block();
    }
}
