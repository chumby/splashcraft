// The same calls as Test.as makes, run by node: prints what Test.as should trace.
import fs from 'node:fs';
const out = [];
const trace = (...a) => out.push(a.join(' '));
const load = async (f, i) =>
  (await WebAssembly.instantiate(fs.readFileSync(new URL(f, import.meta.url)), i)).instance.exports;
const hex = (n) => (n >>> 0).toString(16);
const long = (v) => { v = BigInt.asUintN(64, v); return hex(Number(v >> 32n)) + ':' + hex(Number(v & 0xffffffffn)); };
const num = (v) => { const b = new DataView(new ArrayBuffer(8)); b.setFloat64(0, v); return hex(b.getUint32(0)) + ':' + hex(b.getUint32(4)); };

const c = await load('clib.wasm', { env: { report: (i, s) => trace('report', i, num(s)), scale: (x, i) => x * i } });
const text = (m, p, n) => new TextDecoder().decode(new Uint8Array(m.buffer, p, n));
const write = (m, p, s) => { const b = new TextEncoder().encode(s); new Uint8Array(m.buffer).set(b, p); return b.length; };
const g = c.greeting();
let n = 0; while (new Uint8Array(c.memory.buffer)[g + n]) n++;
trace('greeting', text(c.memory, g, n));
const p = c.buffer();
n = write(c.memory, p, 'The quick brown fox jumps over the lazy dog');
trace('crc32', hex(c.crc32(p, n)), hex(c.crc32(p, 0)));
trace('fnv64', long(c.fnv64(p, n)));
for (let o = 0; o < 3; o++) {
  const v = new DataView(c.memory.buffer);
  for (let i = 0, x = 7; i < 200; i++) { x = (x * 69069 + 1) % 65521; v.setInt32(p + i * 4, x - 30000, true); }
  c.sort(p, 200, o);
  const a = [];
  for (let i = 0; i < 200; i++) a.push(v.getInt32(p + i * 4, true));
  trace('sort', o, a.join());
}
trace('orbit', num(c.orbit(2000)));
trace('floats', num(c.floats(1.7, 0.3, 500)));
for (const s of ['', 'abcde', 'dddeeecabx', 'zzfaa', 'ccbbaaedc!']) { n = write(c.memory, p, s + '\0'); trace('tokens', c.tokens(p)); }
trace('collatz', c.collatz(27n), c.collatz(63728127n), c.collatz(9007199254740993n));
for (const v of [0n, 7n, 4294967296n, 1234567890123456789n, 18446744073709551615n]) { n = c.digits(BigInt.asIntN(64, v), p); trace('digits', text(c.memory, p, n)); }
trace('callback', num(c.callback(4)));
trace('count', c.count(4), c.count(-10), c.count(0));
trace('divide', c.divide(-7, 2), c.divide(100, -7));
try { c.divide(1, 0); trace('no trap'); } catch (e) { trace('trap'); }
trace('after', c.count(1));
trace('grow', c.grow(2), c.grow(1));

const r = await load('rlib.wasm', {});
const q = r.alloc(4096);
n = write(r.memory, q, 'the cat and the dog and THE bird: a Straße, ein Café, the end');
trace('words', text(r.memory, q, r.words(q, n, 4096)));
const L = [0n, 1n, -1n, 2n, 10n, 31n, 32n, 33n, 63n, 64n, 255n, -128n, 32768n, 65537n, 2147483647n, 2147483648n, 4294967295n, 4294967296n, -4294967296n,
  1000000007n, 137438953471n, 9007199254740991n, 9007199254740993n, -9007199254740995n, 1234567890123456789n, -1234567890123456789n,
  0x7fffffffffffffffn, -0x8000000000000000n, 0x5fffffc000000001n, 0x4010000000000000n, -0x3fe0000000000000n, 0x4f800001n];
let x = 88172645463325252n;
for (let i = 0; i < 12; i++) { x ^= BigInt.asUintN(64, x << 13n); x ^= x >> 7n; x ^= BigInt.asUintN(64, x << 17n); L.push(BigInt.asIntN(64, x)); }
out.unshift('longs ' + L.map(long).join(' '));
const mix = (h, v) => (Math.imul(h, 31) + v) | 0;
for (let op = 0; op <= 30; op++) {
  const line = [];
  for (const a of L) { let h = 0; for (const b of L) { const v = BigInt.asUintN(64, r.ops64(op, a, b)); h = mix(mix(h, Number(v & 0xffffffffn) | 0), Number(v >> 32n) | 0); } line.push(hex(h)); }
  trace('ops64', op, line.join(' '));
}
const I = L.map((v) => Number(BigInt.asIntN(32, v)));
for (let op = 0; op <= 18; op++) {
  const line = [];
  for (const a of I) { let h = 0; for (const b of I) h = mix(h, r.ops32(op, a, b)); line.push(hex(h)); }
  trace('ops32', op, line.join(' '));
}
const F = [0, -0, 1, -1, 0.5, -0.5, 1.5, 2.5, -2.5, 3.7, -3.7, 1e-10, 16777217, 2147483647.5, -2147483649, 4294967295.9, 4294967296, 9007199254740993,
  9.3e18, -9.3e18, 1.9e19, 1e300, -1e-300, 3.4e38, 1.1754943508222875e-38, Infinity, -Infinity, NaN, 0.1, 123456.789];
for (let op = 0; op <= 29; op++) {
  if (op > 16 && op < 20) continue;
  const line = [];
  for (const a of F) { let h = 0; for (const b of F) { const v = BigInt.asUintN(64, r.opsf(op, a, b)); h = mix(mix(h, Number(v & 0xffffffffn) | 0), Number(v >> 32n) | 0); } line.push(hex(h)); }
  trace('opsf', op, line.join(' '));
}
console.log(out.join('\n'));
