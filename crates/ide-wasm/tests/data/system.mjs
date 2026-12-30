// node system.mjs system.wasm > system.txt: what tests/run.rs's `system` prints, by node's
// WASI on a new folder.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { WASI } from 'node:wasi';
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'wasi-'));
const [root, io] = ['root', 'io'].map((d) => path.join(dir, d));
fs.mkdirSync(path.join(root, 'in'), { recursive: true });
fs.mkdirSync(io);
fs.writeFileSync(path.join(root, 'in/given.txt'), 'by the movie\n');
fs.writeFileSync(path.join(io, 'in'), '1 2\nthree\n-40 7\n');
const fd = [fs.openSync(path.join(io, 'in')), fs.openSync(path.join(io, 'out'), 'a')];
const wasi = new WASI({ version: 'preview1', args: ['program', 'one', 'two words', 'é'], env: { LANG: 'C' },
  preopens: { '/': root }, stdin: fd[0], stdout: fd[1], stderr: fd[1], returnOnExit: true });
const m = await WebAssembly.instantiate(fs.readFileSync(process.argv[2]), wasi.getImportObject());
const code = wasi.start(m.instance);
console.log(fs.readFileSync(path.join(io, 'out'), 'utf8'));
console.log(`exit ${code}, ${fs.readFileSync(path.join(root, 'kept.txt'), 'utf8')}, ${fs.readdirSync(root).sort()}`);
fs.rmSync(dir, { recursive: true });
