#!/usr/bin/env bash
# The CI checks, runnable locally: tools/ci.sh  (PLAN M0, §3a)
set -euo pipefail
cd "$(dirname "$0")/.."
step() { printf '\n== %s\n' "$*"; }

step "format"
# Not --all: that also checks path dependencies (the CFL crates), which follow CFL's rustfmt.toml.
cargo fmt --check

step "clippy (native)"
cargo clippy --workspace --all-targets -q -- -D warnings

step "tests"
cargo test --workspace -q

step "wasm32: every library crate (the compilers too) and the SplashCraft web build"
cargo check -q --target wasm32-unknown-unknown -p ide-xfl -p ide-flabin -p ide-model -p ide-render -p ide-tween -p ide-geom -p ide-command -p ide-jsfl -p ide-publish -p ide-player -p splashcraft -p as2c -p as3c -p as3c-abc -p as3c-syntax

if command -v cargo-deny >/dev/null; then
  step "cargo deny (pure Rust: C-dependency bans, licences)"
  cargo deny check bans licenses sources
else
  echo "cargo-deny not installed; skipping (cargo install cargo-deny --locked)"
fi
step "ok"
