#!/bin/sh
# Flatpak bundles of SplashCraft for x86_64 and arm64 (aarch64), into target/packages/:
#
#   packaging/flatpak/build.sh [x86_64] [aarch64]     (both when none is given)
#
# Builds the binaries (packaging/linux/build-binaries.sh), then runs flatpak-builder on
# com.blueocty.SplashCraft.yml for each architecture and exports a single-file bundle
# (`flatpak install --user splashcraft-<version>-<arch>.flatpak` installs it; the runtime
# comes from Flathub). Once per machine:
#
#   sudo apt install flatpak flatpak-builder qemu-user-static     (qemu: the other architecture)
#   flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
#
# flatpak-builder fetches the runtime and SDK for each architecture itself (--install-deps-from).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root"
[ $# -eq 0 ] && set -- x86_64 aarch64
"$root/packaging/linux/build-binaries.sh" "$@"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
work="$root/target/flatpak"
out="$root/target/packages"
mkdir -p "$work" "$out"
# A repository without its config is what CI's Rust cache leaves of an earlier run's (it drops
# files from target/ and keeps the folders); flatpak can't export into it, so start a new one.
[ -f "$work/repo/config" ] || rm -rf "$work/repo"
# flatpak-builder keeps its cache (.flatpak-builder) in the current folder.
cd "$work"
for arch in "$@"; do
  echo "== Flatpak for $arch"
  flatpak-builder --user --arch="$arch" --install-deps-from=flathub --force-clean \
    --repo="$work/repo" "$work/build-$arch" "$here/com.blueocty.SplashCraft.yml"
  flatpak build-bundle --arch="$arch" \
    --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "$out/splashcraft-$version-$arch.flatpak" com.blueocty.SplashCraft
done
ls -l "$out"/*.flatpak
