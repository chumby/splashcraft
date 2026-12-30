#!/bin/sh
# Builds clib.wasm (zig's clang) and rlib.wasm (rustc), and their results in V8 (node):
# expected.txt, which tests/run.rs compares the player's with.
set -eu
cd "$(dirname "$0")"
zig cc -target wasm32-freestanding -O2 -nostdlib -Wl,--no-entry -Wl,--strip-all -o clib.wasm clib.c
rustc --edition 2024 --crate-type cdylib --target wasm32-unknown-unknown -O -C panic=abort \
  -C strip=symbols -o rlib.wasm rlib.rs
node reference.mjs > expected.txt
zig cc -target wasm32-wasi -O2 -Wl,--strip-all -o system.wasm system.c
node --no-warnings system.mjs system.wasm > system.txt
zig cc -target wasm32-wasi -O2 -mexec-model=reactor -Wl,--strip-all -o library.wasm library.c
ls -l *.wasm expected.txt system.txt
