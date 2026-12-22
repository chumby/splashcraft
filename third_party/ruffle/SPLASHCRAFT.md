# Ruffle in SplashCraft

The parts of [Ruffle](https://github.com/ruffle-rs/ruffle) (MIT or Apache-2.0, `LICENSE.md`)
that SplashCraft's player is built from, changed for it: `core`, `flv`, `render` (wgpu),
`swf`, `tools/asc`, `video`, `wstr`. Left out: Ruffle's history, its tests, its web and desktop
players. `UPSTREAM` is the commit they come from.

- Our changes are marked: `splashcraft` in names, `SplashCraft:` in comments.
- `patches/` has those made in a Ruffle checkout until 2026-12-17, one file a commit (with
  the names they had then); later ones are in this repository's history.
- All of them, as one patch: `tools/ruffle-update.sh --diff <ruffle checkout>`.
- A newer Ruffle: `tools/ruffle-update.sh <ruffle checkout> <commit>` (a three-way merge).
- Ruffle's own tests need a full checkout: apply that patch there.
- The folder is a Cargo workspace of its own (`exclude` in SplashCraft's `Cargo.toml`).
