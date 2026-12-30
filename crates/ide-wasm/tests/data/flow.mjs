// node flow.mjs flow.wasm > flow.txt: what tests/run.rs's `flow` makes of flow.wat, by V8.
// (The test writes flow.wasm to the path in WASM_TEST_FLOW.)
import fs from 'node:fs';
const f = (await WebAssembly.instantiate(fs.readFileSync(process.argv[2]))).instance.exports;
const a = [];
const long = (v) => a.push(Number(BigInt.asIntN(32, v)), Number(BigInt.asIntN(32, v >> 32n)));
for (let i = 0; i < 5; i++) a.push(f.leave(i & 1), f.carry(i), f.table(i), f.ifs(i * 2), f.selects(i - 1), f.order(i), f.early(i));
for (let i = 1; i < 100; i += 23) long(f.fib(i));
long(f.before(-5, (3n << 32n) + 20n));
console.log(a.join());
