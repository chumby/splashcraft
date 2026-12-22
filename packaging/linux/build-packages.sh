#!/bin/sh
# .deb and .rpm packages of SplashCraft for x86_64 and arm64 (aarch64), into target/packages/:
#
#   packaging/linux/build-packages.sh [x86_64] [aarch64]     (both when none is given)
#
# Builds the binaries first (build-binaries.sh: glibc 2.31, cargo-zigbuild), then packs them
# with cargo-deb and cargo-generate-rpm (`cargo install --locked cargo-deb
# cargo-generate-rpm`; both are pure Rust, so neither dpkg-dev nor rpmbuild is needed). The
# package contents are in crates/splashcraft/Cargo.toml ([package.metadata.deb] and
# [package.metadata.generate-rpm]). The Flatpak and the snap have their own scripts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root"
[ $# -eq 0 ] && set -- x86_64 aarch64
"$here/build-binaries.sh" "$@"
out="$root/target/packages"
mkdir -p "$out"
for arch in "$@"; do
  triple="$arch-unknown-linux-gnu"
  # The binary is already stripped (build-binaries.sh).
  deb=$(cargo deb -p splashcraft --no-build --no-strip --target "$triple" | tail -n 1)
  cp "$deb" "$out/"
  cargo generate-rpm -p crates/splashcraft --target "$triple"
  cp "target/$triple/generate-rpm/"splashcraft-*."$arch".rpm "$out/"
done
ls -l "$out"
